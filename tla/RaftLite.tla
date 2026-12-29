------------------------------ MODULE RaftLite ------------------------------
\* The design of `minikv::raft`, small enough for TLC to try every order of events.
\*
\* Inside one term only the leader writes entries, so an index and a term name one
\* entry. The model therefore keeps the term of each entry and leaves out its data.
\*
\* The network is the set of all messages ever sent. A message can be received at any
\* time, any number of times, or never. That covers loss, delay, reordering and repeats.
EXTENDS Naturals, Sequences, FiniteSets, TLC

CONSTANTS
    Nodes, None,   \* the nodes, and a value that is no node
    MaxTerm, MaxLog, MaxCrashes,   \* bounds, to keep the search finite
    \* Design mistakes that can be switched on, to see TLC find them:
    CommitOldTerms,    \* breaks R5: a majority is enough, whatever the entry's term
    ForgetVote,        \* breaks R4: a restart forgets the vote
    BlindTruncate      \* breaks R6: every Append cuts the log after its last entry

VARIABLES
    term, vote, log,           \* on disk: survive a crash
    role, commit, votes, match,\* in memory
    msgs, crashes,
    leaders,                   \* history: every <<term, node>> that led
    chosen                     \* history: every committed entry, as [i, t, by]

vars == <<term, vote, log, role, commit, votes, match, msgs, crashes, leaders, chosen>>

Min(a, b) == IF a < b THEN a ELSE b
Max(a, b) == IF a > b THEN a ELSE b
Majority(S) == 2 * Cardinality(S) > Cardinality(Nodes)
LastTerm(l) == IF l = <<>> THEN 0 ELSE l[Len(l)]
TermAt(l, i) == IF i = 0 THEN 0 ELSE l[i]
NoMatch == [p \in Nodes |-> 0]

Init ==
    /\ term = [n \in Nodes |-> 0]      /\ vote = [n \in Nodes |-> None]
    /\ log = [n \in Nodes |-> <<>>]    /\ role = [n \in Nodes |-> "Follower"]
    /\ commit = [n \in Nodes |-> 0]    /\ votes = [n \in Nodes |-> {}]
    /\ match = [n \in Nodes |-> NoMatch]
    /\ msgs = {}  /\ crashes = 0  /\ leaders = {}  /\ chosen = {}

-----------------------------------------------------------------------------
\* What one node does. `s` is its state: a record with the fields of a node.

State(n) == [term |-> term[n], vote |-> vote[n], log |-> log[n], role |-> role[n],
             commit |-> commit[n], votes |-> votes[n], match |-> match[n]]

\* A message from a later term makes any node a follower in that term.
Learn(s, t) == IF t > s.term
               THEN [s EXCEPT !.term = t, !.vote = None, !.role = "Follower", !.votes = {}, !.match = NoMatch]
               ELSE s

Win(s) == [s EXCEPT !.role = "Leader", !.votes = {}, !.match = NoMatch]

DoCampaign(n, s) ==
    LET c == [s EXCEPT !.term = @ + 1, !.vote = n, !.role = "Candidate", !.votes = {n}]
    IN  [s |-> IF Majority({n}) THEN Win(c) ELSE c,
         out |-> {[type |-> "RequestVote", from |-> n, to |-> p, term |-> c.term,
                   lastIndex |-> Len(c.log), lastTerm |-> LastTerm(c.log)] : p \in Nodes \ {n}}]

DoRequestVote(n, s0, m) ==
    LET s == Learn(s0, m.term)
        fresh == \/ m.lastTerm > LastTerm(s.log)
                 \/ m.lastTerm = LastTerm(s.log) /\ m.lastIndex >= Len(s.log)
        yes == m.term = s.term /\ s.vote \in {None, m.from} /\ fresh
    IN  [s |-> IF yes THEN [s EXCEPT !.vote = m.from] ELSE s,
         out |-> {[type |-> "Vote", from |-> n, to |-> m.from, term |-> s.term, granted |-> yes]}]

DoVote(n, s0, m) ==
    LET s == Learn(s0, m.term)
        counts == m.granted /\ m.term = s.term /\ s.role = "Candidate"
        v == s.votes \cup {m.from}
    IN  [s |-> IF ~counts THEN s
               ELSE IF Majority(v) THEN Win([s EXCEPT !.votes = v]) ELSE [s EXCEPT !.votes = v],
         out |-> {}]

\* Keep what matches; from the first conflict on, take the leader's entries.
\* rule: R6 v1
Merge(l, prev, new) ==
    LET same == \A i \in 1..Len(new) : prev + i <= Len(l) => l[prev + i] = new[i]
    IN  IF same /\ prev + Len(new) <= Len(l) /\ ~BlindTruncate THEN l
        ELSE SubSeq(l, 1, prev) \o new

DoAppend(n, s0, m) ==
    LET s1 == Learn(s0, m.term)
        old == m.term < s1.term
        s == IF old THEN s1 ELSE [s1 EXCEPT !.role = "Follower", !.votes = {}]
        fits == m.prev <= Len(s.log) /\ TermAt(s.log, m.prev) = m.prevTerm
        ok == ~old /\ fits
        proved == m.prev + Len(m.entries)
    IN  [s |-> IF ok THEN [s EXCEPT !.log = Merge(@, m.prev, m.entries),
                                    !.commit = Max(@, Min(m.commit, proved))]
               ELSE s,
         out |-> {[type |-> "AppendReply", from |-> n, to |-> m.from, term |-> s.term,
                   ok |-> ok, match |-> IF ok THEN proved ELSE 0]}]

\* The largest index a majority has, if the rule of R5 lets the leader commit it.
\* rule: R5 v1
Committable(n, s) ==
    LET has(i) == {n} \cup {p \in Nodes : s.match[p] >= i}
        can == {i \in 1..Len(s.log) : Majority(has(i)) /\ (s.log[i] = s.term \/ CommitOldTerms)}
    IN  IF can = {} THEN s.commit
        ELSE Max(s.commit, CHOOSE i \in can : \A j \in can : j <= i)

DoAppendReply(n, s0, m) ==
    LET s == Learn(s0, m.term)
        counts == m.ok /\ m.term = s.term /\ s.role = "Leader"
        s2 == [s EXCEPT !.match[m.from] = Max(@, m.match)]
    IN  [s |-> IF counts THEN [s2 EXCEPT !.commit = Committable(n, s2)] ELSE s, out |-> {}]

DoReceive(n, s, m) ==
    CASE m.type = "RequestVote" -> DoRequestVote(n, s, m)
      [] m.type = "Vote"        -> DoVote(n, s, m)
      [] m.type = "Append"      -> DoAppend(n, s, m)
      [] m.type = "AppendReply" -> DoAppendReply(n, s, m)

DoPropose(n, s) == LET s2 == [s EXCEPT !.log = Append(@, s.term)]
                   IN  [s2 EXCEPT !.commit = Committable(n, s2)]

\* rule: R4 v1
DoCrash(s) == [s EXCEPT !.role = "Follower", !.commit = 0, !.votes = {},
                        !.match = NoMatch,
                        !.vote = IF ForgetVote THEN None ELSE @]

\* An Append that node n may send as leader in state s.
LegalAppend(n, s, m) ==
    /\ s.role = "Leader" /\ m.type = "Append" /\ m.from = n /\ m.to \in Nodes \ {n}
    /\ m.term = s.term
    /\ m.prev + Len(m.entries) <= Len(s.log)
    /\ m.prevTerm = TermAt(s.log, m.prev)
    /\ m.entries = SubSeq(s.log, m.prev + 1, m.prev + Len(m.entries))
    /\ m.commit <= s.commit

-----------------------------------------------------------------------------
\* The steps of the whole system.

Become(n, s) ==
    /\ term' = [term EXCEPT ![n] = s.term]    /\ vote' = [vote EXCEPT ![n] = s.vote]
    /\ log' = [log EXCEPT ![n] = s.log]       /\ role' = [role EXCEPT ![n] = s.role]
    /\ commit' = [commit EXCEPT ![n] = s.commit]
    /\ votes' = [votes EXCEPT ![n] = s.votes] /\ match' = [match EXCEPT ![n] = s.match]
    /\ leaders' = IF s.role = "Leader" THEN leaders \cup {<<s.term, n>>} ELSE leaders
    /\ chosen' = chosen \cup {[i |-> i, t |-> s.log[i], by |-> s.term] :
                              i \in {j \in 1..s.commit : \A c \in chosen : c.i # j \/ c.t # s.log[j]}}

Campaign(n) ==
    /\ role[n] # "Leader" /\ term[n] < MaxTerm
    /\ LET r == DoCampaign(n, State(n)) IN Become(n, r.s) /\ msgs' = msgs \cup r.out
    /\ UNCHANGED crashes

\* A reply that says no can only make its receiver learn a later term, which the
\* RequestVote or Append of that term does too. Leaving it out keeps the search small.
Yes(out) == {m \in out : (m.type = "Vote" => m.granted) /\ (m.type = "AppendReply" => m.ok)}

Receive(n) ==
    \E m \in msgs :
        /\ m.to = n
        /\ m.term >= term[n]   \* an older one changes nothing
        /\ LET r == DoReceive(n, State(n), m) IN Become(n, r.s) /\ msgs' = msgs \cup Yes(r.out)
        /\ UNCHANGED crashes

Propose(n) ==
    /\ role[n] = "Leader" /\ Len(log[n]) < MaxLog
    /\ Become(n, DoPropose(n, State(n)))
    /\ UNCHANGED <<msgs, crashes>>

Send(n) ==
    /\ role[n] = "Leader"
    /\ \E p \in Nodes \ {n}, prev \in 0..Len(log[n]) :
          msgs' = msgs \cup {[type |-> "Append", from |-> n, to |-> p, term |-> term[n],
                              prev |-> prev, prevTerm |-> TermAt(log[n], prev),
                              entries |-> SubSeq(log[n], prev + 1, Len(log[n])),
                              commit |-> commit[n]]}
    /\ UNCHANGED <<term, vote, log, role, commit, votes, match, crashes, leaders, chosen>>

Crash(n) ==
    /\ crashes < MaxCrashes /\ crashes' = crashes + 1
    /\ Become(n, DoCrash(State(n)))
    /\ UNCHANGED msgs

Next == \E n \in Nodes : Campaign(n) \/ Receive(n) \/ Propose(n) \/ Send(n) \/ Crash(n)
Spec == Init /\ [][Next]_vars

\* The nodes are interchangeable, so TLC needs to look at only one naming of them.
Symmetry == Permutations(Nodes)

-----------------------------------------------------------------------------
\* >>> HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.
\* >>> Normally a person writes these invariants. They are rules R1 to R3 of
\* >>> human/contracts/CONTRACTS.md. No person wrote or approved them.

\* rule: R1 v1
R1_OneLeader == \A a, b \in leaders : a[1] = b[1] => a[2] = b[2]

\* rule: R2 v1
R2_SamePrefix ==
    \A a, b \in Nodes : \A i \in 1..Min(Len(log[a]), Len(log[b])) :
        log[a][i] = log[b][i] => SubSeq(log[a], 1, i) = SubSeq(log[b], 1, i)

\* rule: R3 v1
R3_CommittedStays ==
    /\ \A a, b \in chosen : a.i = b.i => a.t = b.t
    /\ \A n \in Nodes : role[n] = "Leader" =>
          \A c \in chosen : c.by < term[n] => c.i <= Len(log[n]) /\ log[n][c.i] = c.t

\* <<< END OF THE HUMAN PART
=============================================================================
