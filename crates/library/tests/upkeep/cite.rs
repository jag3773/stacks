use library::{
    citations::{Scope, library_sources, scope_of},
    traits::LibraryError,
};

use super::*;

#[test]
fn a_reference_a_folder_a_base_and_a_draft_each_stand_for_their_sources() {
    let s = with(&[
        ("References/a.md", "---\ncitekey: a\n---\n[[b]]\n"),
        ("References/sub/b.md", "---\ncitekey: b2\n---\n"),
        ("Drafts/d.md", "As [@b2; @gone] and [[a|A]] say, and [[b]] again.\n"),
        ("sub.base", "filters: file.inFolder(\"References/sub\")\nviews:\n  - type: table\n    name: T\n"),
        ("broken.base", "views: 3\n"),
    ]);
    let names = |scope: &Scope| scope.sources.iter().map(|s| s.path.stem().to_string()).collect::<Vec<_>>();
    let of = |p: &str| scope_of(&s.library, &path(p)).unwrap();
    assert_eq!(library_sources(&s.library).unwrap().len(), 2);
    let itself = of("References/a.md");
    assert_eq!((names(&itself), itself.label.as_str()), (vec!["a".to_string()], "a"), "not what it links to");
    assert_eq!(names(&of("References")), ["a", "b"]);
    assert_eq!(names(&of("References/sub")), ["b"]);
    assert_eq!(names(&of("sub.base")), ["b"]);
    assert_eq!(names(&of("broken.base")), ["a", "b"]);
    let draft = of("Drafts/d.md");
    assert_eq!((names(&draft), draft.missing), (vec!["b".to_string(), "a".to_string()], vec!["gone".to_string()]));
    assert!(matches!(scope_of(&s.library, &path("none.base")), Err(LibraryError::NotFound(_))));
}
