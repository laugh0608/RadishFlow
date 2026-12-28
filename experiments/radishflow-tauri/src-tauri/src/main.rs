mod host;
mod sample;
mod sampling;
mod session;
#[cfg(all(feature = "native-smoke", debug_assertions))]
mod smoke;

fn main() {
    host::run();
}
