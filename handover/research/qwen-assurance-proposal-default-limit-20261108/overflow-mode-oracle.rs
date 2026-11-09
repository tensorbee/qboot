mod subject { include!("subject.rs"); }
fn main() {
    assert_eq!(subject::add(1, 2), 3);
    assert_eq!(subject::add(i32::MAX, 0), i32::MAX);
    assert_eq!(subject::add(i32::MIN, 0), i32::MIN);
    #[cfg(checks_enabled)] {
        assert!(std::panic::catch_unwind(|| subject::add(i32::MAX, 1)).is_err());
        assert!(std::panic::catch_unwind(|| subject::add(i32::MIN, -1)).is_err());
    }
    #[cfg(not(checks_enabled))] {
        assert_eq!(subject::add(i32::MAX, 1), i32::MIN);
        assert_eq!(subject::add(i32::MIN, -1), i32::MAX);
    }
    println!("normal, boundary, overflow and underflow expectations passed");
}
