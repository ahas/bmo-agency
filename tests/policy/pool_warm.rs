use policy::fill_marks;
use policy::pool_warm::POOL_WARM;

#[test]
fn the_margin_leaves_a_lifetime() {
  assert!(POOL_WARM.margin_minutes > 0);
  assert!(!POOL_WARM.native.refusal.trim().is_empty());
}

#[test]
fn a_ping_branch_is_titled_by_its_place() {
  assert_eq!(
    fill_marks(&POOL_WARM.branch.title, &[("place", "co-worker repo 03")]),
    "Warming co-worker repo 03"
  );
}
