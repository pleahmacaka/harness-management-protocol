use tackroom::WindowKind;

#[test]
fn window_kinds_from_minutes() {
    assert_eq!(WindowKind::from_minutes(300), WindowKind::Session);
    assert_eq!(WindowKind::from_minutes(10080), WindowKind::Weekly);
    assert_eq!(WindowKind::from_minutes(43200), WindowKind::Minutes(43200));
}
