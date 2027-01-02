//! Form and TSV operations address the actual Feed and outlet, even when
//! two feeds are edited at once or a stream has temporarily lost its source.
use super::*;
use FeedTarget::{Flow, Pressure, Temperature};
use PasteEdit::{Accept, Preview, Revert};

impl Client {
    pub(super) fn feed_draft(&self, unit: &str) -> &DraftView {
        self.view.drafts.iter().find(|d| d.unit_id == unit).unwrap()
    }

    pub(super) fn form_for(&self, unit: &str) -> &FeedDraftView {
        self.feed_draft(unit).feed.as_deref().unwrap()
    }

    pub(super) fn applied_feed(&self, stream: &str) -> &FeedView {
        self.model()
            .streams
            .iter()
            .find(|s| s.id == stream)
            .unwrap()
            .feed
            .as_ref()
            .unwrap()
    }

    pub(in super::super) fn set_cell(&mut self, unit: &str, target: FeedTarget, text: &str) {
        self.ok(EditFeed {
            unit_id: unit.into(),
            draft_id: self.feed_draft(unit).draft_id.clone(),
            target,
            edit: FeedEdit::Replace { text: text.into() },
        });
    }

    pub(in super::super) fn paste_action(&self, unit: &str, edit: PasteEdit) -> Command {
        PasteFeed {
            draft_id: self.feed_draft(unit).draft_id.clone(),
            unit_id: unit.into(),
            stream_id: self.form_for(unit).stream_id.clone(),
            edit,
        }
    }

    pub(in super::super) fn paste_choice(
        &mut self,
        unit: &str,
        text: &str,
        index: usize,
    ) -> Command {
        let form = self.form_for(unit);
        let preview = Preview {
            anchor: form.fractions[0].component_id.clone(),
            component_ids: form
                .fractions
                .iter()
                .map(|f| f.component_id.clone())
                .collect(),
            source_unit: "mol%".into(),
            text: text.into(),
        };
        self.ok(self.paste_action(unit, preview));
        let preview = self.form_for(unit).paste.as_ref().unwrap();
        assert!(preview.table.valid);
        self.paste_action(
            unit,
            Accept {
                preview_id: preview.preview_id.clone(),
                index,
            },
        )
    }

    pub(super) fn apply_feed(&mut self, unit: &str) {
        let revision = self.model().revision;
        self.ok(ApplyDraft {
            submission_id: self.feed_draft(unit).submission_id.clone().unwrap(),
            intent: ApplyIntent::Apply,
        });
        assert_eq!(self.model().revision, revision + 1);
        self.quiet_model();
    }

    pub(in super::super) fn specify(&mut self, unit: &str, recipe: &str) {
        self.set_cell(unit, Temperature, "330");
        self.set_cell(unit, Pressure, "5");
        self.set_cell(unit, Flow, "10");
        let fill = self.paste_choice(unit, recipe, 0);
        self.ok(fill);
        self.apply_feed(unit);
    }
}

#[test]
fn a_subset_can_be_saved_but_each_added_id_needs_an_explicit_value_to_solve() {
    let mut c = fresh();
    c.create_blank("子集与零值");
    let (feed, stream) = c.export_feed(25.);
    c.select_basis(&[D, C, A]);
    c.specify(&feed, "25\t40\t35");
    let check = c.view.controls.preflight.as_ref().unwrap();
    assert_eq!(check.status, PreflightStatus::Unsupported);
    assert_eq!(check.components, PreflightStatus::Unsupported);
    assert_eq!(check.method, PreflightStatus::Ready);
    assert_eq!(check.parameters, PreflightStatus::Ready);
    assert_eq!(check.binding, PreflightStatus::Ready);
    assert_eq!(c.view.controls.mode, RunMode::Auto);
    c.upgrade();
    c.select_basis(&[D, B, A, C]);
    let check = c.view.controls.preflight.as_ref().unwrap();
    assert_eq!(check.status, PreflightStatus::Missing);
    assert_eq!(check.components, PreflightStatus::Ready);
    assert!(check.issues.iter().any(|issue| {
        issue.unit_id.as_ref() == Some(&feed)
            && issue.component_id.as_deref() == Some(B)
            && issue.field.as_deref() == Some("composition")
    }));
    assert!(
        !c.applied_feed(&stream)
            .overall_mole_fractions
            .contains_key(B)
    );
    c.set_cell(
        &feed,
        FeedTarget::Fraction {
            component_id: B.into(),
        },
        "0",
    );
    assert!(c.view.controls.run_id.is_none());
    c.apply(Feed);
    c.settle();
    let r = &c.view.result.as_ref().unwrap().readings;
    assert_eq!(r.streams.len(), 1);
    assert_eq!(r.streams[0].id, stream);
    assert_eq!(
        r.streams[0].overall_mole_fractions,
        c.applied_feed(&stream).overall_mole_fractions
    );
    assert_eq!(r.streams[0].overall_mole_fractions[B], 0.);
}

#[test]
fn same_value_source_review_can_be_the_last_requirement_for_a_run() {
    let mut c = fresh();
    c.create_blank("同值确认");
    let (first, stream) = c.export_feed(0.);
    let other = c.place(Source, 200., 0.);
    c.select_basis(&[A, B, C, D]);
    c.specify(&first, "22\t18\t25\t35");
    c.commit_edit(TopologyEdit::DeleteUnit { unit_id: first });
    let check = c.view.controls.preflight.as_ref().unwrap();
    assert!(
        check
            .issues
            .iter()
            .any(|i| i.stream_id.as_ref() == Some(&stream))
    );
    c.commit_edit(TopologyEdit::Bind {
        stream_id: stream.clone(),
        source: port(&other, "outlet"),
        sink: None,
    });
    let check = c.view.controls.preflight.as_ref().unwrap();
    assert_eq!(check.status, PreflightStatus::Review);
    assert!(check.issues.iter().any(|issue| {
        issue.category == PreflightStatus::Review
            && issue.stream_id.as_ref() == Some(&stream)
            && issue.unit_id.as_ref() == Some(&other)
    }));
    let graph = c.model().clone();
    let confirm = ConfirmFeedReview {
        review_id: c.basis().reviews[0].review_id.clone().unwrap(),
    };
    c.ok(confirm.clone());
    assert_eq!(c.model(), &graph);
    assert!(c.basis().reviews.is_empty());
    let run = c.view.controls.run_id.clone().unwrap();
    c.reject(confirm);
    assert_eq!(c.view.controls.run_id.as_ref(), Some(&run));
    c.settle();
    let readings = &c.view.result.as_ref().unwrap().readings;
    assert_eq!(readings.steps[0].unit_id, other);
    assert_eq!(readings.streams[0].id, stream);
}

#[test]
fn two_feeds_have_independent_drafts_paste_reverts_and_formal_applications() {
    let mut c = fresh();
    c.create_blank("双进料");
    let (first, one) = c.export_feed(-200.);
    let (second, two) = c.export_feed(200.);
    c.select_basis(&[D, B]);
    let before = c.model().clone();
    let undo = Undo {
        history_id: c.view.controls.history_id.clone().unwrap(),
    };
    let detach = c.prepare_edit(disconnect(&one, TopologyEnd::Source));
    let a = c.paste_choice(&first, "80\t20\n25\t75", 1);
    c.ok(a.clone());
    c.reject(a);
    let b = c.paste_choice(&second, "60\n40", 0);
    c.ok(b);
    assert_eq!(c.view.controls.pending_drafts, 2);
    assert!(!c.view.controls.can_select_package);
    c.reject(SelectPackage);
    c.reject(undo);
    c.reject(detach);
    assert_eq!(c.model(), &before);
    assert!(c.form_for(&first).can_revert_paste && c.form_for(&second).can_revert_paste);
    c.ok(c.movement(&first, -180., 15.));
    c.set_cell(&first, Temperature, "315");
    c.set_cell(&first, Pressure, "4.5");
    c.set_cell(&first, Flow, "9");
    c.apply_feed(&first);
    assert_eq!(c.view.controls.pending_drafts, 1);
    let feed = c.applied_feed(&one).clone();
    assert_eq!(feed.temperature_k, 315.);
    assert_eq!(feed.pressure_pa, 4_500_000.);
    assert_eq!(feed.total_molar_flow_mol_s, 9.);
    assert_eq!(feed.overall_mole_fractions[B], 0.25);
    assert_eq!(feed.overall_mole_fractions[D], 0.75);
    assert!(!c.form_for(&first).can_revert_paste);
    assert!(c.form_for(&second).can_revert_paste);
    c.ok(c.paste_action(&second, Revert));
    assert!(
        c.form_for(&second)
            .fractions
            .iter()
            .all(|f| f.cell.text.is_empty())
    );
    c.specify(&second, "100\t0");
    let other = c.applied_feed(&two).clone();
    assert_eq!(other.overall_mole_fractions[B], 1.);
    assert_eq!(other.overall_mole_fractions[D], 0.);
    c.back();
    assert_eq!(c.applied_feed(&one), &feed);
    assert!(
        c.model()
            .streams
            .iter()
            .find(|s| s.id == two)
            .unwrap()
            .feed
            .is_none()
    );
    c.forward();
    assert_eq!(c.applied_feed(&two), &other);
    assert_eq!(c.symbol_x(&first), -180.);
}

#[test]
fn explicit_zero_on_an_orphan_blocks_removal_until_the_stream_is_deleted() {
    let mut c = fresh();
    c.create_blank("孤立流股");
    let (feed, stream) = c.export_feed(0.);
    c.select_basis(&[C, A]);
    c.specify(&feed, "100\t0");
    c.commit_edit(disconnect(&stream, TopologyEnd::Source));
    let graph = c.model().clone();
    let candidate = c.begin_basis();
    for row in &c.basis().components {
        if row.id == A || row.id == C {
            assert_eq!(row.stream_ids, [stream.as_str()]);
        } else {
            assert!(row.stream_ids.is_empty());
        }
    }
    let error = c.send(select(&candidate, &[A]), Outcome::Rejected).unwrap();
    assert_eq!(error.code, "studio.pr76.incompatible_components");
    assert_eq!(error.component_ids, [C]);
    assert_eq!(error.stream_ids, [stream.as_str()]);
    assert_eq!(c.model(), &graph);
    c.send(
        DiscardPackage {
            candidate_id: candidate,
        },
        Outcome::Cancelled,
    );
    c.commit_edit(TopologyEdit::DeleteStream {
        stream_id: stream.clone(),
    });
    c.select_basis(&[A]);
    c.back();
    c.back();
    assert_eq!(c.model().streams[0].id, stream);
    c.select_basis(&[A, C]);
    c.back();
    assert_eq!(c.applied_feed(&stream).overall_mole_fractions[C], 0.);
}

#[test]
fn added_ids_are_blank_even_when_the_existing_total_is_one_and_old_previews_cannot_fill() {
    let mut c = fresh();
    c.create_blank("增补组分");
    let (feed, stream) = c.export_feed(0.);
    c.select_basis(&[A, C]);
    c.specify(&feed, "25\t75");
    let before = c.applied_feed(&stream).clone();
    let old = c.paste_choice(&feed, "50\t50", 0);
    c.select_basis(&[C, A]);
    c.reject(old);
    assert!(c.form_for(&feed).paste.is_none());
    let old = c.paste_choice(&feed, "40\t60", 0);
    c.select_basis(&[C, A, B]);
    c.reject(old);
    assert_eq!(c.applied_feed(&stream), &before);
    let form = c.form_for(&feed);
    assert_eq!(form.fractions[1].component_id, B);
    assert!(form.fractions[1].cell.text.is_empty());
    assert!(!form.normalized && form.total.is_none());
    assert!(c.feed_draft(&feed).submission_id.is_none());
    c.upgrade();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    c.select_basis(&[B, C, A]);
    assert_eq!(c.applied_feed(&stream), &before);
    assert!(c.form_for(&feed).fractions[1].cell.text.is_empty());
    c.set_cell(
        &feed,
        FeedTarget::Fraction {
            component_id: B.into(),
        },
        "0",
    );
    c.apply_feed(&feed);
    let fractions = &c.applied_feed(&stream).overall_mole_fractions;
    assert_eq!([fractions[A], fractions[B], fractions[C]], [0.25, 0., 0.75]);
}

#[test]
fn only_changing_source_requires_review_and_an_applied_edit_also_clears_it() {
    let mut c = fresh();
    c.create_blank("改接复核");
    let (feed, stream) = c.export_feed(0.);
    let target = c.place(Heater, 340., 0.);
    let other = c.place(Source, 0., 125.);
    c.select_basis(&[A, B]);
    c.specify(&feed, "60\t40");
    c.commit_edit(bind(&stream, &feed, &target));
    assert!(c.basis().reviews.is_empty());
    let stale = c.paste_choice(&feed, "45\t55", 0);
    c.commit_edit(bind(&stream, &other, &target));
    c.reject(stale);
    let review = c.basis().reviews[0].clone();
    assert_eq!(review.unit_id, other);
    assert_eq!(review.stream_id, stream);
    let old = ConfirmFeedReview {
        review_id: review.review_id.unwrap(),
    };
    c.back();
    c.reject(old.clone());
    assert!(c.basis().reviews.is_empty());
    c.forward();
    c.reject(old.clone());
    assert_eq!(c.basis().reviews[0].unit_id, other);
    c.set_cell(&other, Flow, "13");
    c.reject(old);
    assert!(c.basis().reviews[0].review_id.is_none());
    c.apply_feed(&other);
    assert!(c.basis().reviews.is_empty());
    assert_eq!(c.applied_feed(&stream).total_molar_flow_mol_s, 13.);
    c.back();
    assert_eq!(c.basis().reviews[0].unit_id, other);
    assert_eq!(c.applied_feed(&stream).total_molar_flow_mol_s, 10.);
    c.forward();
    assert!(c.basis().reviews.is_empty());
}

#[test]
fn source_overrides_and_stream_composition_are_reviewed_together_and_not_migrated() {
    let mut c = fresh();
    c.create_blank("来源指定值");
    c.select_basis(&[A, C]);
    let (first, one) = c.export_feed(0.);
    let (second, two) = c.export_feed(280.);
    let downstream = c.place(Valve, 700., 15.);
    c.specify(&first, "30\t70");
    c.specify(&second, "80\t20");
    c.set_cell(&second, Temperature, "343");
    c.set_cell(&second, Pressure, "7");
    c.set_cell(&second, Flow, "22");
    c.apply_feed(&second);
    c.commit_edit(bind(&one, &first, &downstream));
    c.commit_edit(disconnect(&two, TopologyEnd::Source));
    c.commit_edit(bind(&one, &second, &downstream));
    let result = c.applied_feed(&one);
    assert_eq!(result.temperature_k, 343.);
    assert_eq!(result.pressure_pa, 7_000_000.);
    assert_eq!(result.total_molar_flow_mol_s, 10.);
    assert_eq!(result.overall_mole_fractions[A], 0.30);
    let review = &c.basis().reviews[0];
    assert_eq!(review.stream_id, one);
    assert_eq!(review.unit_id, second);
    let confirm = ConfirmFeedReview {
        review_id: review.review_id.clone().unwrap(),
    };
    c.select_basis(&[A, B, C]);
    c.reject(confirm);
    assert!(c.basis().reviews[0].review_id.is_none());
    c.back();
    assert!(c.view.package.bound.is_none());
    c.select_basis(&[C, A]);
    let graph = c.model().clone();
    c.ok(ConfirmFeedReview {
        review_id: c.basis().reviews[0].review_id.clone().unwrap(),
    });
    assert_eq!(c.model(), &graph);
    assert!(c.basis().reviews.is_empty());
    c.forward();
    assert_eq!(c.model().components.len(), 3);
    c.back();
    c.back();
    assert_eq!(c.bound(&first, "outlet"), Some(one.as_str()));
    c.back();
    assert_eq!(c.bound(&second, "outlet"), Some(two.as_str()));
    assert_eq!(c.applied_feed(&two).total_molar_flow_mol_s, 22.);
    assert_eq!(c.applied_feed(&one).temperature_k, 330.);
    assert_eq!(c.applied_feed(&two).overall_mole_fractions[C], 0.20);
    assert!(c.basis().reviews.is_empty());
}
