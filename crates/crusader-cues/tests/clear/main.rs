//! Nothing of a soldier goes through anything else of him: arms, hands, weapon and shield keep out
//! of head, trunk, legs and each other, as thick as the models are, through every stroke, guard
//! and recovery with every weapon. What is measured is the figure as it is drawn.

mod watch;

#[test]
fn nothing_goes_through_anything() {
    let wrong = watch::all("");
    assert!(
        wrong.is_empty(),
        "{} things:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
