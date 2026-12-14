use serde_json::{json, Value};
use vectory_vim::capability::{Capabilities, Capability, Support};
use vectory_vim::ledger::{CapabilityEffect, CapabilityEntry};

#[test]
fn vim_and_svg_capabilities_and_directional_ledgers_have_expected_json(
) -> Result<(), serde_json::Error> {
    let vim = Capabilities::vim();
    let svg = Capabilities::svg();

    assert_eq!(
        serde_json::from_str::<Value>(&vim.to_json().to_string())?,
        json!({
            "transparency": "full",
            "shadings.linear": "partial",
            "shadings.radial": "partial",
            "shadings.mesh": "partial",
            "clipping": "none",
            "text_semantics": "none",
            "color_spaces.srgb": "full",
            "color_spaces.non_srgb": "none"
        })
    );
    assert_eq!(
        serde_json::from_str::<Value>(&svg.to_json().to_string())?,
        json!({
            "transparency": "partial",
            "shadings.linear": "partial",
            "shadings.radial": "partial",
            "shadings.mesh": "partial",
            "clipping": "partial",
            "text_semantics": "partial",
            "color_spaces.srgb": "partial",
            "color_spaces.non_srgb": "partial"
        })
    );

    assert_eq!(
        serde_json::from_str::<Value>(&CapabilityEntry::ledger_json(&vim.diff(&svg)).to_string())?,
        json!([
            {"feature": "transparency", "effect": "approximated"},
            {"feature": "shadings.linear", "effect": "kept"},
            {"feature": "shadings.radial", "effect": "kept"},
            {"feature": "shadings.mesh", "effect": "kept"},
            {"feature": "clipping", "effect": "kept"},
            {"feature": "text_semantics", "effect": "kept"},
            {"feature": "color_spaces.srgb", "effect": "approximated"},
            {"feature": "color_spaces.non_srgb", "effect": "kept"}
        ])
    );
    assert_eq!(
        serde_json::from_str::<Value>(&CapabilityEntry::ledger_json(&svg.diff(&vim)).to_string())?,
        json!([
            {"feature": "transparency", "effect": "kept"},
            {"feature": "shadings.linear", "effect": "kept"},
            {"feature": "shadings.radial", "effect": "kept"},
            {"feature": "shadings.mesh", "effect": "kept"},
            {"feature": "clipping", "effect": "dropped"},
            {"feature": "text_semantics", "effect": "dropped"},
            {"feature": "color_spaces.srgb", "effect": "kept"},
            {"feature": "color_spaces.non_srgb", "effect": "dropped"}
        ])
    );
    Ok(())
}

#[test]
fn diff_handles_every_source_and_target_level() {
    use CapabilityEffect::{Approximated, Dropped, Kept};
    use Support::{Full, None, Partial};

    let feature = Capability::Transparency;
    let levels = [Full, Partial, None];
    let expected = [
        [Kept, Approximated, Dropped],
        [Kept, Kept, Dropped],
        [Kept, Kept, Kept],
    ];
    for (source_level, effects) in levels.into_iter().zip(expected) {
        let source = Capabilities::new([(feature, source_level)]);
        for (target_level, effect) in levels.into_iter().zip(effects) {
            let target = if target_level == None {
                Capabilities::new([])
            } else {
                Capabilities::new([(feature, target_level)])
            };
            assert!(source
                .diff(&target)
                .contains(&CapabilityEntry { feature, effect }));
        }
    }
}
