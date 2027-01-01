//! Order workspace events, modal input and background receipt collection.
use super::*;

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn update(&mut self, ctx: &egui::Context) {
        let before = self.begin_pr76_pass(ctx);
        let workspace = egui::Id::new("studio-workspace");
        ctx.accesskit_node_builder(workspace, |node| {
            node.set_role(egui::accesskit::Role::GenericContainer)
        });
        ctx.with_accessibility_parent(workspace, || self.update_window_contents(ctx, workspace));
        // Cancellation and dismissal must precede acceptance of queued work.
        self.poll_design(ctx);
        self.finish_pr76_pass(ctx, before);
    }

    fn confirmation_owns_accesskit_input(&self) -> bool {
        self.export_overwrite_pending()
            || self.pending_unit_deletion.is_some()
            || self.pending_format_upgrade.is_some()
            || self
                .project_open
                .pending_close_window_confirmation
                .is_some()
    }

    fn update_window_contents(&mut self, ctx: &egui::Context, workspace: egui::Id) {
        self.poll_pr76_basis(ctx);
        self.sync_pr76_inputs();
        self.reconcile_reconnect_picker();
        self.reconcile_browser_session();
        self.poll_background_runs(ctx);
        self.reconcile_flow_path();
        if self.render_background_exit(ctx) {
            return;
        }

        if self.render_design_confirmation(ctx) {
            return;
        }
        self.resolve_activity_log_return_focus();
        if self.render_read_only_project(ctx) {
            return;
        }
        let confirming = self.confirmation_owns_accesskit_input();
        let actions = if confirming {
            ctx.accesskit_node_builder(workspace, |node| node.set_hidden());
            // AccessKit clicks in egui 0.31 target IDs even below a modal backdrop.
            ctx.input_mut(|input| {
                input
                    .events
                    .extract_if(.., |event| {
                        matches!(event, egui::Event::AccessKitActionRequest(_))
                    })
                    .collect()
            })
        } else {
            Vec::new()
        };
        self.update_workspace(ctx, actions);
        if confirming != self.confirmation_owns_accesskit_input() {
            ctx.request_repaint();
        }
    }
}
