//! One real node, and this test plays the two others. Only from there can one see what a node
//! really sends, and so whether a flag reaches the replication.

use minikv::codec::{decode_frame, encode_frame};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

struct Node(Child, std::path::PathBuf);

impl Drop for Node {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn number(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[3 + 8 * at..][..8].try_into().unwrap())
}

/// Votes yes. Says ok to entries if `agrees`. Tells `seen` for each message with entries the
/// index of the last one and how many there are.
fn play(id: u8, listener: TcpListener, addrs: String, agrees: bool, seen: Sender<(u64, u64)>) {
    let node = addrs.split(',').next().unwrap().to_string();
    for conn in listener.incoming() {
        let (mut conn, mut bytes, mut out) = (BufReader::new(conn.unwrap()), Vec::new(), None);
        conn.read_line(&mut String::new()).unwrap();
        let mut some = [0; 4096];
        while let Ok(n @ 1..) = conn.read(&mut some) {
            bytes.extend(&some[..n]);
            while let Ok((msg, used)) = decode_frame(&bytes) {
                let mut reply = vec![id, 0];
                match msg[2] {
                    1 => reply.extend([&[2][..], &number(msg, 0).to_le_bytes(), &1u64.to_le_bytes()].concat()),
                    3 => {
                        let (mut rest, mut count) = (&msg[35..], 0);
                        while !rest.is_empty() {
                            rest = &rest[16 + number(&[&[0; 3], rest].concat(), 1) as usize..];
                            count += 1;
                        }
                        let last = number(msg, 1) + count;
                        let _ = if count > 0 { seen.send((last, count)) } else { Ok(()) };
                        reply.extend([&[4][..], &number(msg, 0).to_le_bytes(), &1u64.to_le_bytes(), &last.to_le_bytes()].concat());
                    }
                    _ => {}
                }
                let says = msg[2] == 1 || agrees;
                bytes.drain(..used);
                conn.get_mut().write_all(&[6]).unwrap();
                if says {
                    let back: &mut TcpStream = out.get_or_insert_with(|| {
                        let mut back = TcpStream::connect(&node).unwrap();
                        writeln!(back, "minikv-node {id} {addrs}").unwrap();
                        back
                    });
                    let _ = back.write_all(&encode_frame(&reply).unwrap());
                }
            }
        }
    }
}

/// How many entries came in the first message that carried this one.
fn first_with(seen: &Receiver<(u64, u64)>, index: u64) -> u64 {
    loop {
        let (last, count) = seen.recv_timeout(Duration::from_secs(5)).expect("the node sends its entries");
        if last >= index {
            return count;
        }
    }
}

// rule: F3 v1, R8 v1
#[test]
fn f3_a_flag_changes_what_a_node_really_sends() {
    let listeners: Vec<_> = (0..3).map(|_| TcpListener::bind("127.0.0.1:0").unwrap()).collect();
    let addrs = listeners.iter().map(|l| l.local_addr().unwrap().to_string()).collect::<Vec<_>>().join(",");
    let dir = std::env::temp_dir().join(format!("minikv-wire-{}", std::process::id()));
    let mut listeners = listeners.into_iter();
    drop(listeners.next());
    let (tell, seen) = channel();
    for ((id, agrees), listener) in [(1, true), (2, false)].into_iter().zip(listeners) {
        let (addrs, tell) = (addrs.clone(), if agrees { channel().0 } else { tell.clone() });
        thread::spawn(move || play(id, listener, addrs, agrees, tell));
    }
    let child = Command::new(env!("CARGO_BIN_EXE_minikv")).arg(&dir).args(["node", "0", &addrs]).stderr(Stdio::null()).spawn().unwrap();
    let _node = Node(child, dir);

    let ask = |line: &str| {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            let answer = TcpStream::connect(addrs.split(',').next().unwrap()).ok().and_then(|mut conn| {
                writeln!(conn, "{line}").ok()?;
                let mut answer = String::new();
                BufReader::new(conn).read_line(&mut answer).ok()?;
                Some(answer.trim().to_string())
            });
            match answer.as_deref() {
                None | Some("" | "retry") => thread::sleep(Duration::from_millis(10)),
                Some(answer) => return answer.to_string(),
            }
        }
        panic!("no answer to {line}");
    };
    // Node 2 never confirms anything. So the old way sends it everything again with each write.
    let mut put = || {
        let index = ask("put milk 2").strip_prefix("ok ").unwrap().parse().unwrap();
        (index, first_with(&seen, index))
    };
    let old_way = [put(), put(), put()];
    assert!(old_way.iter().all(|(index, sent)| sent == index), "off: everything unconfirmed goes out each time, {old_way:?}");
    assert_eq!(ask("flag new-send on"), "ok");
    let new_way = [put(), put(), put()];
    assert!(new_way.iter().all(|(_, sent)| *sent == 1), "on: only the new entry goes out, {new_way:?}");
    assert_eq!(ask("flag new-send off"), "ok");
    let (index, sent) = put();
    assert_eq!(sent, index, "off again: everything unconfirmed goes out");
}
