use super::*;

#[test]
fn smart_prototype_boundary_and_set_membership() {
    let mut rows = std::array::from_fn::<_, 4, _>(|_| Row::new("Track.mp3".into()));
    rows[0].bpm = Some(123.);
    rows[1].bpm = Some(130.);
    rows[1].timing.fixed = Some(124.);
    rows[2].bpm = Some(125.);
    let mut smart = Smart::default();
    for (op, want) in [
        (Operator::GreaterThan, [false, false, true, false]),
        (Operator::LessThan, [true, false, false, false]),
        (Operator::AtMost, [true, true, false, false]),
        (Operator::Is, [false, true, false, false]),
        (Operator::IsNot, [true, false, true, true]),
        (Operator::AtLeast, [false, true, true, false]),
    ] {
        smart.rules[0].op = op;
        assert_eq!(rows.each_ref().map(|r| smart.matches(r)), want);
    }
    for row in &mut rows[..2] {
        row.tags.set_edits(["".into(), "Café".into(), "".into()]);
    }
    smart.rules.push(Rule {
        field: Field::Artist,
        op: Operator::Contains,
        value: "FÉ".into(),
    });
    assert_eq!(
        rows.each_ref().map(|r| smart.matches(r)),
        [false, true, false, false]
    );
    smart.any = true;
    assert_eq!(
        rows.each_ref().map(|r| smart.matches(r)),
        [true, true, true, false]
    );
    smart.rules[1] = Rule {
        field: Field::Title,
        op: Operator::DoesNotContain,
        value: ".mp3".into(),
    };
    assert!(smart.matches(&rows[3]));
    smart.rules[1].field = Field::Filename;
    assert!(!smart.matches(&rows[3]));
}

#[test]
fn smart_rejects_bad_rules_before_saving() {
    let mut smart = Smart::default();
    assert!(smart.validate().is_ok());
    for value in ["NaN", "-inf", "1e9999", "abc", ""] {
        smart.rules[0].value = value.into();
        assert!(smart.validate().is_err());
    }
    smart.rules.clear();
    assert!(smart.validate().is_err());
}

#[test]
fn smart_dates_are_ordered_and_missing_dates_stay_unknown() {
    let mut row = Row::new("Track.mp3".into());
    row.added = None;
    let mut smart = Smart::default();
    smart.rules[0] = Rule {
        field: Field::Added,
        op: Operator::AtLeast,
        value: "2024-02-29".into(),
    };
    assert!(smart.validate().is_ok());
    assert!(!smart.matches(&row));
    for (date, expected) in [
        ("2024-02-28", false),
        ("2024-02-29", true),
        ("2024-03-01", true),
    ] {
        row.added = Some(date.into());
        assert_eq!(smart.matches(&row), expected);
    }
    for bad in ["2025-02-29", "2024-2-29", "2024-03"] {
        smart.rules[0].value = bad.into();
        assert!(smart.validate().is_err());
    }
}
