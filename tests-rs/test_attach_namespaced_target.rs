// `-L ns attach-session -t $N` looked for `ns__ns__work`: the id resolves to
// `ns__work`, and attach put the namespace in front once more.
use super::*;

#[test]
fn the_namespace_is_added_once() {
    assert_eq!(attach_target_base(Some("ns"), "ns__work"), "ns__work");
    assert_eq!(attach_target_base(Some("ns"), "=work"), "ns__work");
    assert_eq!(attach_target_base(Some("ns"), "=%23work"), "ns__%23work");
    assert_eq!(attach_target_base(None, "work"), "work");
}
