#[macro_export]
macro_rules! trace {
    ($($arg:tt)*) => {
        log::debug!(target: "clio.trace", $($arg)*)
    };
}
