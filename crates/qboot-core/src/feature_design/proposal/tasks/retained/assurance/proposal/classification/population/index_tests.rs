#![allow(clippy::unwrap_used)]
use super::indexes::{Family, UnitIndex, enumerate};
use Family::{Guard, Skill};
use std::{collections::HashSet, sync::mpsc, time::Duration};
fn unit(surface: usize, family: Family, item: usize) -> UnitIndex {
    UnitIndex {
        surface,
        family,
        item,
    }
}
#[test]
fn both_families_appear_once_in_the_exact_surface_order() {
    assert_eq!(
        enumerate(2, 2, 1, 6).unwrap(),
        vec![
            unit(0, Skill, 0),
            unit(0, Skill, 1),
            unit(0, Guard, 0),
            unit(1, Skill, 0),
            unit(1, Skill, 1),
            unit(1, Guard, 0),
        ]
    );
}
#[test]
fn a_registry_family_never_depends_on_the_other_being_present() {
    assert_eq!(
        enumerate(2, 0, 1, 4096).unwrap(),
        vec![unit(0, Guard, 0), unit(1, Guard, 0)]
    );
    assert_eq!(
        enumerate(1, 2, 0, 4096).unwrap(),
        vec![unit(0, Skill, 0), unit(0, Skill, 1)]
    );
}
#[test]
fn hard_and_lower_limits_refuse_the_whole_population_without_truncation() {
    assert!(enumerate(1, 4097, 0, usize::MAX).is_err());
    assert!(enumerate(2, 2, 1, 5).is_err());
    assert!(enumerate(1, 0, 1, 0).is_err());
    let all = enumerate(1024, 2, 2, usize::MAX).unwrap();
    assert_eq!(all.len(), 4096);
    assert_eq!(all.first(), Some(&unit(0, Skill, 0)));
    assert_eq!(all.last(), Some(&unit(1023, Guard, 1)));
    // Bounds plus uniqueness and full cardinality establish completeness without
    // computing expected rows with a second copy of the implementation loop.
    assert!(all.iter().all(|u| u.surface < 1024 && u.item < 2));
    assert_eq!(all.iter().copied().collect::<HashSet<_>>().len(), 4096);
    let key = |u: &UnitIndex| (u.surface, if u.family == Skill { 0 } else { 1 }, u.item);
    assert!(all.windows(2).all(|pair| key(&pair[0]) < key(&pair[1])));
}
#[test]
fn count_overflow_is_an_error_even_before_an_empty_surface_shortcut() {
    assert!(enumerate(1, usize::MAX, 1, usize::MAX).is_err());
    assert!(enumerate(0, usize::MAX, 1, usize::MAX).is_err());
    assert!(enumerate(usize::MAX, 2, 0, usize::MAX).is_err());
}
#[test]
fn empty_population_does_not_iterate_large_counts_or_allocate_output() {
    assert_eq!(enumerate(0, usize::MAX, 0, 0).unwrap(), vec![]);
    assert_eq!(enumerate(0, 0, 0, 0).unwrap(), vec![]);
    let (sender, receiver) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        sender.send(enumerate(usize::MAX, 0, 0, 0)).unwrap();
    });
    assert_eq!(
        receiver
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .unwrap(),
        vec![]
    );
    worker.join().unwrap();
}
