use std::cell::Cell;

thread_local! {
    static LOCK_WAIT_MS: Cell<f64> = const { Cell::new(0.0) };
}

pub fn add_lock_wait_ms(ms: f64) {
    LOCK_WAIT_MS.with(|w| w.set(w.get() + ms));
}

pub fn take_lock_wait_ms() -> f64 {
    LOCK_WAIT_MS.with(|w| w.replace(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_add_up_until_taken() {
        take_lock_wait_ms();
        add_lock_wait_ms(1.5);
        add_lock_wait_ms(2.0);
        assert_eq!(take_lock_wait_ms(), 3.5);
        assert_eq!(take_lock_wait_ms(), 0.0);
    }
}
