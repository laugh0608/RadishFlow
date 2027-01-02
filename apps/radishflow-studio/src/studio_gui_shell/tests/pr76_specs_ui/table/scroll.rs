//! Use actual wheel input, then compare the same visible cell on both axes.
use super::*;
use egui::{FullOutput, MouseWheelUnit, Vec2, vec2};

fn draw(s: &mut Session, events: Vec<Event>) -> FullOutput {
    s.ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1060., 635.))),
            focused: true,
            events,
            ..Default::default()
        },
        |ctx| s.app.update(ctx),
    )
}

fn click(s: &mut Session, name: &str) {
    let tree = draw(s, vec![]).platform_output.accesskit_update.unwrap();
    draw(
        s,
        vec![Event::AccessKitActionRequest(ActionRequest {
            target: control(&tree, name),
            action: Action::Click,
            data: None,
        })],
    );
}

fn wheel(s: &mut Session, pos: Pos2, delta: Vec2) {
    draw(
        s,
        vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..18 {
        draw(s, vec![]);
    }
}

fn position(s: &mut Session, value: &str) -> Pos2 {
    let text = rendered_text_rects(&draw(s, vec![]));
    let rect = text
        .iter()
        .find(|(t, _)| t == value)
        .unwrap_or_else(|| {
            panic!(
                "missing {value} {:?}",
                text.iter()
                    .filter(|(_, r)| r.left() > 280. && r.left() < 680.)
                    .collect::<Vec<_>>()
            )
        })
        .1;
    rect.center()
}

#[test]
fn scrolled_composition_keeps_both_offsets_and_row_focus_from_dock_and_results() {
    for dock in [false, true] {
        let mut s = converged();
        s.ctx.style_mut(|style| style.animation_time = 0.);
        click(
            &mut s,
            if dock {
                "流程结果表"
            } else {
                "查看结果"
            },
        );
        click(&mut s, "摩尔组成");
        for _ in 0..4 {
            draw(&mut s, vec![]);
        }
        let header = position(&mut s, "comp-a (mol%)");
        let first = position(&mut s, "s-feed");
        let second = position(&mut s, "s-heated");
        let pitch = second.y - first.y;
        let original_y = first.y + 4. * pitch;
        wheel(&mut s, header, vec2(-52., -85.));
        let before = position(&mut s, "40.395058");
        assert!(
            before.y < original_y - 10. && before.x < header.x - 20.,
            "{dock} {before:?}, {header:?}"
        );
        for _ in 0..2 {
            draw(
                &mut s,
                vec![Event::PointerMoved(before), pointer(before, true)],
            );
            draw(&mut s, vec![pointer(before, false)]);
        }
        if dock {
            click(&mut s, "查看流股详情");
        }
        click(&mut s, "返回原表");
        for _ in 0..4 {
            draw(&mut s, vec![]);
        }
        let tree = draw(&mut s, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        assert_eq!(tree.focus, control(&tree, "s-vap"));
        let after = position(&mut s, "40.395058");
        assert!(
            before.distance(after) < 1.0,
            "dock={dock} before={before:?} after={after:?}"
        );
    }
}
