use super::*;

fn pointing_client() -> crate::client::state::ClientState {
    let mut shell = hover_state();
    let mut next = surface();
    next.surface_revision += 1;
    next.frame.hyperlinks.push("https://example.com/".into());
    next.frame.cells[1].hyperlink = Some(0);
    // Pi already underlines labels; the pointer must change even if the frame does not.
    next.frame.cells[1].modifier |= Modifier::UNDERLINED.bits();
    shell.set_pane_surface(next);
    let mouse = hover_mouse(&shell, 1, 0);
    shell.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    let mut client = crate::client::state::ClientState::test_new();
    client.mouse_capture_active = true;
    client.shell_mouse_capture_preference = true;
    client.shell = Some(shell);
    client
}

fn present_pointer(client: &mut crate::client::state::ClientState) -> Vec<u8> {
    let frame = client.shell.as_mut().unwrap().compose(106, 20).unwrap();
    let mut output = Vec::new();
    assert!(client.try_present_frame_to(&mut output, frame));
    output
}

#[test]
fn stationary_ctrl_press_and_release_update_pointer_without_mouse_motion() {
    for code in [57442, 57448] {
        let mut client = pointing_client();
        let shell = client.shell.as_mut().unwrap();
        let mouse = MouseEvent {
            modifiers: KeyModifiers::empty(),
            ..hover_mouse(shell, 1, 0)
        };
        shell.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
        assert!(!String::from_utf8(present_pointer(&mut client))
            .unwrap()
            .contains("\x1b]22;hand2\x1b\\"));
        for _ in 0..2 {
            let outcome = client
                .shell
                .as_mut()
                .unwrap()
                .handle_input_bytes(format!("\x1b[{code};5u").as_bytes());
            assert!(outcome.repaint);
            assert!(
                client.shell.as_ref().unwrap().input_leases.is_empty(),
                "pure modifiers are not held pane keys"
            );
            assert!(
                outcome.requests.is_empty(),
                "modifier feedback must not synthesize pane mouse input"
            );
            assert!(
                outcome.actions.is_empty(),
                "a local link must not invoke a plugin"
            );
            assert!(String::from_utf8(present_pointer(&mut client))
                .unwrap()
                .contains("\x1b]22;hand2\x1b\\"));
            let outcome = client
                .shell
                .as_mut()
                .unwrap()
                .handle_input_bytes(format!("\x1b[{code};1:3u").as_bytes());
            assert!(outcome.repaint);
            assert!(outcome.requests.is_empty());
            assert!(String::from_utf8(present_pointer(&mut client))
                .unwrap()
                .contains("\x1b]22;\x1b\\"));
        }
    }
}

#[test]
fn stationary_ctrl_keeps_feedback_when_another_control_or_shift_is_held() {
    let mut client = pointing_client();
    present_pointer(&mut client);
    let shell = client.shell.as_mut().unwrap();
    // The aggregate modifier bit is authoritative when one of two Ctrl keys is released.
    for bytes in [
        b"\x1b[57448;5u".as_slice(),
        b"\x1b[57442;5:3u",
        b"\x1b[57441;6u",
        b"\x1b[57441;5:3u",
    ] {
        shell.handle_input_bytes(bytes);
        assert!(shell.has_hovered_link());
        assert!(shell.input_leases.is_empty());
    }
    shell.handle_input_bytes(b"\x1b[57448;1:3u");
    assert!(!shell.has_hovered_link());
}

#[test]
fn stationary_ctrl_does_not_reuse_pointer_after_blur_resize_or_mouse_down() {
    for invalidation in 0..4 {
        let mut client = pointing_client();
        let shell = client.shell.as_mut().unwrap();
        let mouse = MouseEvent {
            modifiers: KeyModifiers::empty(),
            ..hover_mouse(shell, 1, 0)
        };
        shell.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
        match invalidation {
            0 => {
                shell.handle_input_bytes(b"\x1b[O\x1b[I");
            }
            1 => {
                shell.compose(110, 20);
                shell.compose(106, 20);
            }
            2 => {
                shell.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(crossterm::event::MouseButton::Left),
                    ..mouse
                })]);
            }
            _ => {
                // A pixel-only resize also invalidates the surface without changing rows/cols.
                let frame = shell.pane_surface.as_ref().unwrap().clone();
                shell.invalidate_pane_surface();
                shell.set_pane_surface(frame);
                shell.compose(106, 20);
            }
        }
        shell.handle_input_bytes(b"\x1b[57442;5u");
        assert!(!shell.has_hovered_link());
    }
}

#[test]
fn stationary_ctrl_uses_lookup_for_text_and_ignores_reply_after_key_release() {
    let mut state = hover_state();
    let mouse = MouseEvent {
        modifiers: KeyModifiers::empty(),
        ..hover_mouse(&state, 1, 0)
    };
    assert!(state
        .handle_raw_events(vec![RawInputEvent::Mouse(mouse)])
        .actions
        .is_empty());
    let id = hover_request(&state.handle_input_bytes(b"\x1b[57442;5u"));
    assert!(resolve_hover(&mut state, &id));
    state.handle_input_bytes(b"\x1b[57442;1:3u");
    assert!(!state.has_hovered_link());
    let id = hover_request(&state.handle_input_bytes(b"\x1b[57448;5u"));
    state.handle_input_bytes(b"\x1b[57448;1:3u");
    assert!(!resolve_hover(&mut state, &id));
    assert!(state.link_hover.is_none());
}

#[test]
fn stationary_ctrl_report_all_requires_confirmed_support_and_mouse_capture() {
    for supported in [false, true] {
        for capture in [false, true] {
            let mut state = hover_state();
            state.config.mouse_capture = capture;
            state.set_host_modifier_reporting_supported(supported);
            assert_eq!(
                state.host_keyboard_report_all_requested(),
                supported && capture
            );
            state.mode = ClientShellMode::Navigate;
            assert!(
                state.host_keyboard_report_all_requested(),
                "existing navigation policy is unchanged"
            );
        }
    }
}

#[test]
fn stationary_ctrl_rejects_last_position_after_invalid_pixel_motion() {
    let mut client = pointing_client();
    let shell = client.shell.as_mut().unwrap();
    shell.handle_pixel_mouse(
        b"\x1b[<35;9999;9999M",
        crate::input::mouse::HostGeometry::new(106, 20, 848, 320).unwrap(),
    );
    shell.handle_input_bytes(b"\x1b[57442;5u");
    assert!(!shell.has_hovered_link());
}

#[test]
fn ctrl_required_pointer_clears_on_unmodified_motion_and_control_release() {
    for release in [
        None,
        Some(crossterm::event::ModifierKeyCode::LeftControl),
        Some(crossterm::event::ModifierKeyCode::RightControl),
    ] {
        let mut client = pointing_client();
        assert!(String::from_utf8(present_pointer(&mut client))
            .unwrap()
            .contains("\x1b]22;hand2\x1b\\"));
        let shell = client.shell.as_mut().unwrap();
        let ctrl = hover_mouse(shell, 1, 0);
        let event = match release {
            None => RawInputEvent::Mouse(MouseEvent {
                modifiers: KeyModifiers::empty(),
                ..ctrl
            }),
            Some(key) => RawInputEvent::Key(
                crate::input::TerminalKey::new(KeyCode::Modifier(key), KeyModifiers::empty())
                    .with_kind(crossterm::event::KeyEventKind::Release),
            ),
        };
        let outcome = shell.handle_raw_events(vec![event]);
        assert!(outcome.repaint);
        assert!(outcome.actions.is_empty());
        assert!(!shell.has_hovered_link());
        let output = String::from_utf8(present_pointer(&mut client)).unwrap();
        assert!(output.contains("\x1b]22;\x1b\\"));
        assert!(!output.contains("\x1b]22;hand2\x1b\\"));

        client
            .shell
            .as_mut()
            .unwrap()
            .handle_raw_events(vec![RawInputEvent::Mouse(ctrl)]);
        assert!(String::from_utf8(present_pointer(&mut client))
            .unwrap()
            .contains("\x1b]22;hand2\x1b\\"));
    }
}

#[test]
fn ctrl_required_ignores_late_lookup_after_modifier_release() {
    let mut state = hover_state();
    let ctrl = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(ctrl)]));
    state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        modifiers: KeyModifiers::empty(),
        ..ctrl
    })]);
    assert!(!resolve_hover(&mut state, &id));
    assert!(state.link_hover.is_none());
    assert!(!state.has_hovered_link());
}

#[test]
fn link_pointer_changes_once_without_exposing_host_hyperlinks() {
    let mut client = pointing_client();
    let first = String::from_utf8(present_pointer(&mut client)).unwrap();
    assert!(first.contains("\x1b]22;hand2\x1b\\"));
    assert!(
        !first.contains("https://example.com/"),
        "native clicks must not bypass plugins"
    );
    assert!(!String::from_utf8(present_pointer(&mut client))
        .unwrap()
        .contains("\x1b]22;"));

    client.shell.as_mut().unwrap().clear_link_hover();
    let reset = String::from_utf8(present_pointer(&mut client)).unwrap();
    assert!(reset.contains("\x1b]22;\x1b\\"));
    assert!(!String::from_utf8(present_pointer(&mut client))
        .unwrap()
        .contains("\x1b]22;"));
}

#[test]
fn link_pointer_resets_for_focus_content_mode_and_capture_changes() {
    for clear in 0..5 {
        let mut client = pointing_client();
        present_pointer(&mut client);
        let shell = client.shell.as_mut().unwrap();
        match clear {
            0 => {
                shell.handle_raw_events(vec![RawInputEvent::OuterFocusLost]);
            }
            1 => {
                let mut next = shell.pane_surface.as_ref().unwrap().clone();
                next.surface_revision += 1;
                next.panes[0].content_revision += 2;
                shell.set_pane_surface(next);
            }
            2 => {
                shell.mode = ClientShellMode::Navigate;
            }
            3 => {
                client.shell_mouse_capture_preference = false;
            }
            _ => {
                client.mouse_capture_active = false;
            }
        }
        let output = String::from_utf8(present_pointer(&mut client)).unwrap();
        assert!(output.contains("\x1b]22;\x1b\\"), "reset case {clear}");
    }
}

#[test]
fn empty_surface_patch_still_restores_link_pointer() {
    let mut client = pointing_client();
    present_pointer(&mut client);
    client.shell.as_mut().unwrap().clear_link_hover();
    let mut output = Vec::new();
    assert!(client
        .present_surface_patch_to(
            &mut output,
            ClientComposedSurfacePatch {
                rows: vec![],
                cursor: None,
            }
        )
        .unwrap());
    assert!(String::from_utf8(output)
        .unwrap()
        .contains("\x1b]22;\x1b\\"));
    let mut unchanged = Vec::new();
    assert!(client
        .present_surface_patch_to(
            &mut unchanged,
            ClientComposedSurfacePatch {
                rows: vec![],
                cursor: None,
            }
        )
        .unwrap());
    assert!(unchanged.is_empty());
}

#[test]
fn failed_pointer_flush_reasserts_default_on_next_presentation() {
    struct FlushFails(Vec<u8>);
    impl std::io::Write for FlushFails {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::other("test flush failure"))
        }
    }
    let mut client = pointing_client();
    let frame = client.shell.as_mut().unwrap().compose(106, 20).unwrap();
    let mut failed = FlushFails(Vec::new());
    assert!(!client.try_present_frame_to(&mut failed, frame));
    assert!(String::from_utf8(failed.0)
        .unwrap()
        .contains("\x1b]22;hand2\x1b\\"));
    assert!(client.last_link_pointer.is_none());
    client.shell.as_mut().unwrap().clear_link_hover();
    assert!(String::from_utf8(present_pointer(&mut client))
        .unwrap()
        .contains("\x1b]22;\x1b\\"));
}

#[test]
fn unsupported_scheme_does_not_show_a_hand_or_probe_plugins() {
    let mut state = hover_state();
    let mut next = surface();
    next.surface_revision += 1;
    next.frame.hyperlinks.push("javascript:alert(1)".into());
    next.frame.cells[1].hyperlink = Some(0);
    state.set_pane_surface(next);
    let mouse = hover_mouse(&state, 1, 0);
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    assert!(!state.has_hovered_link());
    assert!(outcome.actions.is_empty());
}

#[test]
fn explicit_hover_releases_the_incremental_patch_fast_path_after_content_changes() {
    let mut client = pointing_client();
    present_pointer(&mut client);
    let make_patch = |shell: &ClientShellState| {
        let current = shell.pane_surface.as_ref().unwrap();
        let mut pane = current.panes[0].clone();
        pane.content_revision += 2;
        crate::protocol::PaneSurfacePatch {
            boot_id: current.boot_id.clone(),
            projection_revision: current.projection_revision,
            base_surface_revision: current.surface_revision,
            surface_revision: current.surface_revision + 1,
            rows: vec![crate::protocol::PaneSurfacePatchRow {
                x: 0,
                y: 0,
                cells: vec![current.frame.cells[0].clone()],
            }],
            panes: vec![pane],
            cursor: None,
        }
    };
    let shell = client.shell.as_mut().unwrap();
    assert!(matches!(
        shell.apply_pane_surface_patch(make_patch(shell)),
        ClientPaneSurfacePatchOutcome::Applied(None)
    ));
    assert!(shell.link_hover.is_none());
    assert!(String::from_utf8(present_pointer(&mut client))
        .unwrap()
        .contains("\x1b]22;\x1b\\"));
    let shell = client.shell.as_mut().unwrap();
    assert!(matches!(
        shell.apply_pane_surface_patch(make_patch(shell)),
        ClientPaneSurfacePatchOutcome::Applied(Some(_))
    ));
}

#[test]
fn deferred_presentation_restores_pointer_on_the_first_full_repaint() {
    let mut client = pointing_client();
    present_pointer(&mut client);
    client.freeze_presentation();
    client.shell.as_mut().unwrap().clear_link_hover();
    let frame = client.shell.as_mut().unwrap().compose(106, 20).unwrap();
    let mut frozen = Vec::new();
    assert!(!client.try_present_frame_to(&mut frozen, frame));
    assert!(
        frozen.is_empty(),
        "frozen frames must not overwrite the committed owner"
    );
    client.unfreeze_presentation();
    let mut patch = Vec::new();
    assert!(!client
        .present_surface_patch_to(
            &mut patch,
            ClientComposedSurfacePatch {
                rows: vec![],
                cursor: None
            }
        )
        .unwrap());
    assert!(
        patch.is_empty(),
        "a requested full repaint must reject the fast path"
    );
    assert!(String::from_utf8(present_pointer(&mut client))
        .unwrap()
        .contains("\x1b]22;\x1b\\"));
}

#[cfg(unix)]
#[test]
fn link_pointer_is_outside_the_synchronized_graphics_frame() {
    let mut client = pointing_client();
    client.kitty_graphics_enabled = true;
    client.queue_native_image_cleanup(42);
    let output = String::from_utf8(present_pointer(&mut client)).unwrap();
    assert!(output.find("\x1b[?2026h").unwrap() < output.find("a=d,").unwrap());
    assert!(output.find("a=d,").unwrap() < output.rfind("\x1b[?2026l").unwrap());
    assert!(output.rfind("\x1b[?2026l").unwrap() < output.find("\x1b]22;hand2\x1b\\").unwrap());
}

fn hover_state() -> ClientShellState {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    state.set_snapshot(Box::new(snapshot()));
    state.set_endpoint_methods(Some(vec!["pane.link.resolve".into()]));
    state.set_pane_surface(surface());
    state.compose(106, 20).unwrap();
    state
}

fn hover_mouse(state: &ClientShellState, col: u16, row: u16) -> MouseEvent {
    let pane = &state.hits.panes[0];
    MouseEvent {
        kind: MouseEventKind::Moved,
        column: pane.inner_rect.x + col,
        row: pane.inner_rect.y + row,
        modifiers: KeyModifiers::CONTROL,
    }
}

fn hover_request(outcome: &ClientShellInput) -> String {
    let [ClientShellAction::Endpoint { request, .. }] = &outcome.actions[..] else {
        panic!("expected one side-effect-free link resolution");
    };
    assert!(matches!(
        request.method,
        crate::api::schema::Method::PaneLinkResolve(_)
    ));
    request.id.clone()
}

fn resolve_hover(state: &mut ClientShellState, id: &str) -> bool {
    let (repaint, actions) = state.handle_endpoint_result(
        "boot-1",
        id,
        Ok(crate::api::schema::ResponseResult::PaneLinkResolved {
            regions: vec![
                crate::api::schema::PaneLinkRegion {
                    row: 0,
                    start_col: 1,
                    end_col: 3,
                },
                crate::api::schema::PaneLinkRegion {
                    row: 1,
                    start_col: 0,
                    end_col: 2,
                },
            ],
        }),
    );
    assert!(
        actions.is_empty(),
        "hover must never open a URL or activate a plugin"
    );
    repaint
}

#[test]
fn ctrl_hover_underlines_wrapped_segments_and_caches_the_link() {
    let mut state = hover_state();
    let mouse = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(resolve_hover(&mut state, &id));
    let frame = state.compose(106, 20).unwrap();
    let pane = &state.hits.panes[0];
    let underlined = |col, row| {
        frame.cells[usize::from(pane.inner_rect.y + row) * usize::from(frame.width)
            + usize::from(pane.inner_rect.x + col)]
        .modifier
            & Modifier::UNDERLINED.bits()
            != 0
    };
    assert!(!underlined(0, 0));
    assert!(underlined(1, 0));
    assert!(underlined(3, 0));
    assert!(underlined(0, 1));
    assert!(underlined(2, 1));
    assert!(!underlined(3, 1));
    let moved = hover_mouse(&state, 2, 1);
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(moved)]);
    assert!(outcome.actions.is_empty());
    assert!(!outcome.repaint);
    assert!(state.selection.is_none());
}

#[test]
fn ctrl_hover_pending_request_does_not_block_another_endpoint_with_the_same_boot_id() {
    use crate::client::endpoint::{
        ClientEndpointId, ClientEndpointStatus, ProfileId, SavedSshEndpoint,
    };
    let mut state = hover_state();
    let mouse = hover_mouse(&state, 1, 0);
    let old_id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    let profile = SavedSshEndpoint {
        id: ProfileId::parse("0123456789abcdef0123456789abcdef").unwrap(),
        label: "Other connection".into(),
        target: "host".into(),
        session: "default".into(),
        enabled: true,
    };
    let endpoint = ClientEndpointId::Ssh(profile.id.clone());
    state.set_endpoint_catalog(&[profile]);
    state.set_endpoint_status(&endpoint, ClientEndpointStatus::Online);
    state.set_endpoint_snapshot(&endpoint, Box::new(snapshot()));
    assert!(state.activate_endpoint_projection(&endpoint));
    assert!(
        state.pending_requests.is_empty(),
        "endpoint switches retire old requests"
    );
    state.set_endpoint_methods(Some(vec!["pane.link.resolve".into()]));
    state.set_pane_surface(surface());
    state.compose(106, 20).unwrap();
    let mouse = hover_mouse(&state, 1, 0);
    let new_id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(
        !resolve_hover(&mut state, &old_id),
        "old endpoint must not paint here"
    );
    assert!(resolve_hover(&mut state, &new_id));
}

#[test]
fn ctrl_hover_coalesces_motion_and_ignores_old_replies() {
    let mut state = hover_state();
    let first = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(first)]));
    for col in [2, 3, 0] {
        let mouse = hover_mouse(&state, col, 1);
        assert!(state
            .handle_raw_events(vec![RawInputEvent::Mouse(mouse)])
            .actions
            .is_empty());
    }
    let (repaint, actions) = state.handle_endpoint_result(
        "boot-1",
        &id,
        Ok(crate::api::schema::ResponseResult::PaneLinkResolved { regions: vec![] }),
    );
    assert!(!repaint);
    assert!(
        matches!(
            &actions[..],
            [ClientShellAction::Endpoint { request, .. }]
                if matches!(&request.method, crate::api::schema::Method::PaneLinkResolve(params)
                    if params.viewport_row == 1 && params.col == 0)
        ),
        "only the latest pointer position should be queried"
    );
    assert!(state.link_hover.as_ref().unwrap().regions.is_empty());
}

#[test]
fn ctrl_hover_clears_on_release_content_change_and_focus_loss() {
    for clear in 0..4 {
        let mut state = hover_state();
        let mouse = hover_mouse(&state, 1, 0);
        let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
        assert!(resolve_hover(&mut state, &id));
        match clear {
            0 => {
                state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                    modifiers: KeyModifiers::empty(),
                    ..mouse
                })]);
            }
            1 => {
                let mut next = surface();
                next.surface_revision += 1;
                next.panes[0].content_revision += 2;
                state.set_pane_surface(next);
            }
            2 => {
                state.handle_raw_events(vec![RawInputEvent::OuterFocusLost]);
            }
            _ => {
                state.handle_raw_events(vec![RawInputEvent::Key(
                    crate::input::TerminalKey::new(
                        KeyCode::Modifier(crossterm::event::ModifierKeyCode::LeftControl),
                        KeyModifiers::empty(),
                    )
                    .with_kind(crossterm::event::KeyEventKind::Release),
                )]);
            }
        }
        assert!(state.link_hover.is_none());
    }
}

#[test]
fn ctrl_hover_content_patch_removes_all_old_underlines() {
    let mut state = hover_state();
    let mouse = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(resolve_hover(&mut state, &id));
    state.compose(106, 20).unwrap();
    let mut pane = surface().panes.remove(0);
    pane.content_revision = 2;
    let patch = crate::protocol::PaneSurfacePatch {
        boot_id: "boot-1".into(),
        projection_revision: 1,
        base_surface_revision: 1,
        surface_revision: 2,
        rows: vec![crate::protocol::PaneSurfacePatchRow {
            x: 0,
            y: 0,
            cells: vec![surface().frame.cells[0].clone()],
        }],
        panes: vec![pane],
        cursor: None,
    };
    assert!(matches!(
        state.apply_pane_surface_patch(patch),
        ClientPaneSurfacePatchOutcome::Applied(None)
    ));
    assert!(state.link_hover.is_none());
    let frame = state.compose(106, 20).unwrap();
    let pane = &state.hits.panes[0];
    for row in 0..2 {
        for col in 0..4 {
            let idx = usize::from(pane.inner_rect.y + row) * usize::from(frame.width)
                + usize::from(pane.inner_rect.x + col);
            assert_eq!(frame.cells[idx].modifier & Modifier::UNDERLINED.bits(), 0);
        }
    }
}

#[test]
fn ctrl_hover_preserves_fast_patches_for_other_panes() {
    let mut state = hover_state();
    let mut next = surface();
    next.surface_revision = 2;
    next.frame.height = 4;
    next.frame.cells.extend(next.frame.cells.clone());
    let mut other = next.panes[0].clone();
    other.pane_id = "pane_2".into();
    other.rect.y = 2;
    other.inner_rect.y = 2;
    next.panes.push(other.clone());
    state.set_pane_surface(next);
    state.compose(106, 20).unwrap();
    let mouse = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    assert!(resolve_hover(&mut state, &id));
    state.compose(106, 20).unwrap();
    other.content_revision = 2;
    let patch = crate::protocol::PaneSurfacePatch {
        boot_id: "boot-1".into(),
        projection_revision: 1,
        base_surface_revision: 2,
        surface_revision: 3,
        rows: vec![crate::protocol::PaneSurfacePatchRow {
            x: 0,
            y: 2,
            cells: vec![surface().frame.cells[0].clone()],
        }],
        panes: vec![other],
        cursor: None,
    };
    assert!(matches!(
        state.apply_pane_surface_patch(patch),
        ClientPaneSurfacePatchOutcome::Applied(Some(_))
    ));
    assert!(!state.link_hover.as_ref().unwrap().regions.is_empty());
}

#[test]
fn ctrl_hover_ignores_late_reply_after_pointer_leaves() {
    let mut state = hover_state();
    let mouse = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        column: 0,
        row: 0,
        ..mouse
    })]);
    assert!(!resolve_hover(&mut state, &id));
    assert!(state.link_hover.is_none());

    let mouse = hover_mouse(&state, 1, 0);
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    state.config.mouse_capture = false;
    assert!(!resolve_hover(&mut state, &id));
    let ignored = state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    assert!(
        ignored.actions.is_empty(),
        "native links must not request Herdr hover"
    );
    assert!(state.link_hover.is_none());
}

#[test]
fn ctrl_hover_is_silent_when_unsupported_or_rejected() {
    let mut state = hover_state();
    state.set_endpoint_methods(Some(vec![]));
    let mouse = hover_mouse(&state, 1, 0);
    assert!(state
        .handle_raw_events(vec![RawInputEvent::Mouse(mouse)])
        .actions
        .is_empty());
    assert!(state.visible_endpoint_notice.is_none());
    state.set_endpoint_methods(Some(vec!["pane.link.resolve".into()]));
    state.clear_link_hover();
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
    state.handle_endpoint_result(
        "boot-1",
        &id,
        Err(ClientShellEndpointError {
            code: Some("endpoint_timeout".into()),
            message: "timeout".into(),
        }),
    );
    assert!(state.visible_endpoint_notice.is_none());
}

#[test]
fn ctrl_hover_explicit_wide_label_includes_the_spacer_cell() {
    let mut state = hover_state();
    state.set_endpoint_methods(Some(vec![]));
    let mut next = surface();
    next.surface_revision += 1;
    next.frame.hyperlinks.push("https://example.com/".into());
    next.frame.cells[1].symbol = "界".into();
    next.frame.cells[1].hyperlink = Some(0);
    next.frame.cells[2].symbol = "".into();
    state.set_pane_surface(next);
    let mouse = hover_mouse(&state, 2, 0);
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    assert!(outcome.actions.is_empty());
    assert!(outcome.repaint);
    let regions = &state.link_hover.as_ref().unwrap().regions;
    assert_eq!(regions.len(), 1);
    assert_eq!((regions[0].start_col, regions[0].end_col), (1, 2));
}

#[test]
#[ignore = "non-gating fixed-geometry hover composition profile"]
fn ctrl_hover_render_scale_profile() {
    for count in [1, 15] {
        let mut state = hover_state();
        let mut next = surface();
        next.surface_revision += 1;
        next.frame =
            FrameData::from_ratatui_buffer(&Buffer::with_lines(vec!["x".repeat(120); 30]), None);
        let template = next.panes[0].clone();
        next.panes.clear();
        for index in 0..count {
            let mut pane = template.clone();
            pane.pane_id = format!("pane_{index}");
            pane.inner_rect = SurfaceRect {
                x: if count == 1 { 0 } else { (index % 5) * 24 },
                y: if count == 1 { 0 } else { (index / 5) * 10 },
                width: if count == 1 { 120 } else { 24 },
                height: if count == 1 { 30 } else { 10 },
            };
            pane.rect = pane.inner_rect;
            next.panes.push(pane);
        }
        state.set_pane_surface(next);
        state.compose(146, 32).unwrap();
        for active in [false, true] {
            if active {
                let pane = state.hits.panes.last().unwrap();
                let mouse = MouseEvent {
                    kind: MouseEventKind::Moved,
                    column: pane.inner_rect.x + 1,
                    row: pane.inner_rect.y,
                    modifiers: KeyModifiers::CONTROL,
                };
                let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]));
                assert!(resolve_hover(&mut state, &id));
            }
            let mut samples = Vec::new();
            for _ in 0..200 {
                let started = std::time::Instant::now();
                std::hint::black_box(state.compose(146, 32).unwrap());
                samples.push(started.elapsed().as_micros());
            }
            samples.sort_unstable();
            eprintln!(
                "ctrl-hover panes={count} active={active} median_us={} p95_us={}",
                samples[100], samples[190]
            );
            assert!(
                state.pending_requests.is_empty(),
                "composition must never resolve links"
            );
        }
    }
}

#[test]
fn ctrl_required_for_explicit_label_without_server_request() {
    let mut state = hover_state();
    state.set_endpoint_methods(Some(vec![]));
    let mut next = surface();
    next.surface_revision += 1;
    next.frame.hyperlinks.push("https://example.com/".into());
    next.frame.cells[1].symbol = "界".into();
    next.frame.cells[1].hyperlink = Some(0);
    next.frame.cells[2].symbol = "".into();
    state.set_pane_surface(next);
    let ctrl = hover_mouse(&state, 2, 0);
    for modifiers in [
        KeyModifiers::empty(),
        KeyModifiers::SHIFT,
        KeyModifiers::ALT,
        KeyModifiers::SUPER,
    ] {
        let outcome =
            state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent { modifiers, ..ctrl })]);
        assert!(outcome.actions.is_empty());
        assert!(!outcome.repaint);
        assert!(
            state.link_hover.is_none(),
            "only Ctrl may enable link feedback"
        );
    }
    let mouse = ctrl;
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    assert!(
        outcome.actions.is_empty(),
        "explicit Ctrl-hover must stay client-local"
    );
    assert!(outcome.repaint);
    let hover = state
        .link_hover
        .as_ref()
        .expect("explicit link under pointer");
    assert_eq!(
        (hover.regions[0].start_col, hover.regions[0].end_col),
        (1, 2)
    );

    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    assert!(outcome.actions.is_empty());
    assert!(
        !outcome.repaint,
        "stationary hover must reuse the cached region"
    );
    state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        column: mouse.column + 1,
        ..mouse
    })]);
    assert!(!state.has_hovered_link());
}

#[test]
fn plain_hover_does_not_probe_text_or_retain_a_ctrl_only_resolution() {
    let mut state = hover_state();
    let ctrl = hover_mouse(&state, 1, 0);
    let plain = MouseEvent {
        modifiers: KeyModifiers::empty(),
        ..ctrl
    };
    assert!(state
        .handle_raw_events(vec![RawInputEvent::Mouse(plain)])
        .actions
        .is_empty());
    assert!(state.link_hover.is_none());
    let id = hover_request(&state.handle_raw_events(vec![RawInputEvent::Mouse(ctrl)]));
    assert!(resolve_hover(&mut state, &id));
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(plain)]);
    assert!(outcome.actions.is_empty());
    assert!(state.link_hover.is_none());
}

#[test]
#[ignore = "non-gating fixed-geometry unmodified hover input profile"]
fn explicit_hover_motion_scale_profile() {
    for count in [1u16, 15] {
        let mut state = hover_state();
        let mut next = surface();
        next.surface_revision += 1;
        next.frame =
            FrameData::from_ratatui_buffer(&Buffer::with_lines(vec!["x".repeat(120); 30]), None);
        next.frame.hyperlinks.push("https://example.com/".into());
        let template = next.panes[0].clone();
        next.panes.clear();
        for index in 0..count {
            let mut pane = template.clone();
            pane.pane_id = format!("pane_{index}");
            pane.inner_rect = SurfaceRect {
                x: if count == 1 { 0 } else { (index % 5) * 24 },
                y: if count == 1 { 0 } else { (index / 5) * 10 },
                width: if count == 1 { 120 } else { 24 },
                height: if count == 1 { 30 } else { 10 },
            };
            pane.rect = pane.inner_rect;
            let linked = usize::from(pane.inner_rect.y) * 120 + usize::from(pane.inner_rect.x) + 1;
            next.frame.cells[linked].hyperlink = Some(0);
            next.panes.push(pane);
        }
        state.set_pane_surface(next);
        state.compose(146, 32).unwrap();
        let pane = state.hits.panes.last().unwrap().clone();
        let mut samples = Vec::new();
        for _ in 0..100 {
            let started = std::time::Instant::now();
            for col in (0..100).map(|i| 1 + i % 2) {
                let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                    kind: MouseEventKind::Moved,
                    column: pane.inner_rect.x + col,
                    row: pane.inner_rect.y,
                    modifiers: KeyModifiers::empty(),
                })]);
                assert!(
                    outcome.actions.is_empty(),
                    "unmodified motion must not perform RPCs"
                );
                std::hint::black_box(state.has_hovered_link());
            }
            samples.push(started.elapsed().as_nanos() / 100);
        }
        samples.sort_unstable();
        eprintln!(
            "explicit-hover panes={count} median_ns_per_event={} p95_ns_per_event={}",
            samples[50], samples[95]
        );
    }
}

#[test]
fn ctrl_hover_groups_contiguous_same_destination_cells_without_server_query() {
    let mut state = hover_state();
    state.set_endpoint_methods(Some(vec![]));
    let mut next = surface();
    next.surface_revision += 1;
    next.frame.hyperlinks.push("https://example.com/".into());
    for idx in 1..7 {
        next.frame.cells[idx].hyperlink = Some(0);
    }
    state.set_pane_surface(next);
    let mouse = hover_mouse(&state, 1, 0);
    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    assert!(outcome.actions.is_empty());
    assert!(outcome.repaint);
    assert_eq!(state.link_hover.as_ref().unwrap().regions.len(), 2);

    let mut next = state.pane_surface.as_ref().unwrap().clone();
    next.surface_revision += 1;
    next.panes[0].content_revision += 2;
    next.frame.cells[3].hyperlink = None;
    state.set_pane_surface(next);
    state.handle_raw_events(vec![RawInputEvent::Mouse(mouse)]);
    let regions = &state.link_hover.as_ref().unwrap().regions;
    assert_eq!(regions.len(), 1, "an unlinked gap must stop grouping");
    assert_eq!(
        (regions[0].row, regions[0].start_col, regions[0].end_col),
        (0, 1, 2)
    );
}
