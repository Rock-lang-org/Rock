use super::*;

#[test]
fn test_crate_context_new() {
    let ctx = CrateContext::new();
    assert!(!ctx.has_crate("std"));
    assert_eq!(ctx.extern_crates().count(), 0);
}
