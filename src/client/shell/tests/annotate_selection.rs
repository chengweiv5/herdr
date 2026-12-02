use super::*;
use crate::config::{ActionKeybinds, Config, CustomCommandAction, CustomCommandKeybind};

/// A headless server has no clipboard, so a plugin action can only work when Herdr
/// hands it the selection from the pane (herdr#3380).
fn annotate_state() -> ClientShellState {
    let mut config = Config::default();
    config.ui.copy_on_select = false;
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
    let mut snapshot = snapshot();
    snapshot.commands = vec![crate::protocol::ClientShellCommand {
        command_id: "annotate.capture".into(),
        binding_label: "a".into(),
        binding_labels: vec!["a".into()],
        action: crate::protocol::ClientShellCommandAction::PluginAction,
        description: None,
    }];
    state.set_snapshot(Box::new(snapshot));
    state.set_pane_surface(surface());
    state.compose(106, 20).expect("composed frame");
    state
        .config
        .keybinds
        .keybinds
        .custom_commands
        .push(CustomCommandKeybind {
            bindings: ActionKeybinds::prefix("a"),
            label: "annotate".into(),
            command: "annotate.capture".into(),
            action: CustomCommandAction::PluginAction,
            description: None,
            width: None,
            height: None,
        });
    state.selection = Some(crate::selection::Selection::absolute_range(
        "pane_1".to_string(),
        (0, 0),
        (0, 5),
    ));
    state
}

fn press(state: &mut ClientShellState, key: crate::input::TerminalKey) -> Vec<ClientShellAction> {
    state
        .handle_raw_events(vec![RawInputEvent::Key(key)])
        .actions
}

fn prefix(state: &mut ClientShellState) {
    let actions = press(
        state,
        crate::input::TerminalKey::new(KeyCode::Char('b'), KeyModifiers::CONTROL),
    );
    assert!(actions.is_empty(), "the prefix key acts on the next key");
}

#[test]
fn a_prefix_plugin_action_receives_the_selection() {
    let mut state = annotate_state();
    prefix(&mut state);
    assert!(
        state.selection.is_some(),
        "the prefix key must not clear the selection a plugin action needs"
    );

    let actions = press(
        &mut state,
        crate::input::TerminalKey::new(KeyCode::Char('a'), KeyModifiers::empty()),
    );

    let [ClientShellAction::Endpoint { request, .. }] = &actions[..] else {
        panic!("expected the plugin action request, got {actions:?}");
    };
    let crate::api::schema::Method::CommandInvoke(params) = &request.method else {
        panic!("expected command invoke, got {:?}", request.method);
    };
    let selection = params
        .selection
        .as_ref()
        .expect("selection reaches the action");
    assert_eq!(selection.pane_id, "pane_1");
    assert!(
        params.selection.is_some(),
        "the action must not fall back to a clipboard this host does not have"
    );
}

#[test]
fn a_key_that_is_not_a_plugin_action_still_clears_the_selection() {
    let mut state = annotate_state();
    press(
        &mut state,
        crate::input::TerminalKey::new(KeyCode::Char('x'), KeyModifiers::empty()),
    );

    assert!(
        state.selection.is_none(),
        "typing into the pane must clear the highlight as before"
    );
}

#[test]
fn a_plugin_action_behind_a_direct_key_receives_the_selection() {
    let mut state = annotate_state();
    state.config.keybinds.keybinds.custom_commands[0].bindings =
        ActionKeybinds::direct("ctrl+alt+a");
    state.selection = Some(crate::selection::Selection::absolute_range(
        "pane_1".to_string(),
        (0, 0),
        (0, 5),
    ));

    let actions = press(
        &mut state,
        crate::input::TerminalKey::new(
            KeyCode::Char('a'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
    );

    let [ClientShellAction::Endpoint { request, .. }] = &actions[..] else {
        panic!("expected the plugin action request, got {actions:?}");
    };
    let crate::api::schema::Method::CommandInvoke(params) = &request.method else {
        panic!("expected command invoke");
    };
    assert!(
        params.selection.is_some(),
        "direct binding keeps the selection"
    );
}
