//! A short run of the simulations, so that `cargo test` has them too.
//! The long runs: `cargo run --release -p testkit --bin dst -- store 0 20000`.

// rule: S1 v1, S2 v1, S3 v1, S4 v1, S7 v2, S8 v1
#[test]
fn stores_survive_their_simulated_lives() {
    for seed in 0..300 {
        testkit::store_sim::run(seed).unwrap();
    }
}

// rule: R1 v1, R2 v1, R3 v1, R4 v1, R7 v1, R8 v2
#[test]
fn clusters_keep_what_they_committed() {
    for seed in 0..150 {
        testkit::cluster::run(seed, 400, false, false).unwrap();
    }
}
