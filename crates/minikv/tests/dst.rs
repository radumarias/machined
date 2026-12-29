//! A short run of the simulations, so that `cargo test` has them too.
//! The long runs: `cargo run --release -p testkit --bin dst -- store 0 20000`.

#[test]
fn stores_survive_their_simulated_lives() {
    for seed in 0..300 {
        testkit::store_sim::run(seed).unwrap();
    }
}

#[test]
fn clusters_keep_what_they_committed() {
    for seed in 0..150 {
        testkit::cluster::run(seed, 400, false, false).unwrap();
    }
}
