//! Input units are transient. A unit switch redraws the exact SI candidate,
//! never a reparsed rounded display string, and cannot relabel invalid text.
use super::*;
use crate::studio_gui_shell::choice_selector::choice_selector;
use rf_types::units::{MeasurementUnit, from_canonical};
use rf_ui::{InputUnitOrigin, NumericEditError, NumericParseOutcome, parse_numeric_input};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Field {
    quantity: QuantityKind,
    display: MeasurementUnit,
    unit: MeasurementUnit,
    original: Option<f64>,
    text: String,
    exact: Option<f64>,
    explicit: bool,
}

impl Field {
    pub(super) fn new(
        quantity: QuantityKind,
        display: MeasurementUnit,
        value: Option<f64>,
    ) -> RfResult<Self> {
        let text = Self::display_text(quantity, display, value)
            .map_err(|e| RfError::invalid_input(e.to_string()))?;
        Ok(Self {
            quantity,
            display,
            unit: display,
            original: value,
            text,
            exact: value,
            explicit: false,
        })
    }

    fn display_text(
        q: QuantityKind,
        unit: MeasurementUnit,
        value: Option<f64>,
    ) -> Result<String, NumericEditError> {
        match value {
            Some(si) => from_canonical(si, q, unit)
                .map(|v| v.to_string())
                .map_err(NumericEditError::Conversion),
            None => Ok(String::new()),
        }
    }

    fn parsed(&self) -> Result<(f64, MeasurementUnit), NumericEditError> {
        if let Some(si) = self.exact {
            return Ok((si, self.unit));
        }
        let origin = if self.explicit {
            InputUnitOrigin::Explicit
        } else {
            InputUnitOrigin::Display
        };
        match parse_numeric_input(&self.text, self.quantity, self.unit, origin) {
            NumericParseOutcome::Value { si, unit, .. } => Ok((si, unit)),
            NumericParseOutcome::Incomplete => Err(NumericEditError::Incomplete),
            NumericParseOutcome::Invalid(error) => Err(NumericEditError::Invalid(error)),
        }
    }

    fn select(&mut self, unit: MeasurementUnit) -> Result<(), NumericEditError> {
        let candidate = if self.text.is_empty() && self.original.is_none() {
            None
        } else {
            let (si, _) = self.parsed()?;
            if !self.in_range(si) {
                return Err(NumericEditError::Rejected(RfError::invalid_input(
                    "PR76 input is out of range",
                )));
            }
            Some(si)
        };
        let text = Self::display_text(self.quantity, unit, candidate)?;
        self.unit = unit;
        self.text = text;
        self.exact = candidate;
        self.explicit = true;
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn replace(&mut self, text: &str) {
        self.text = text.into();
        self.edited();
    }

    fn edited(&mut self) {
        self.exact = None;
        // A pasted suffix selects the draft unit. Further edits without a
        // suffix use that unit even if the project display changes.
        if let Ok((_, unit)) = self.parsed() {
            self.unit = unit;
        }
    }

    pub(super) fn refresh(&mut self, display: MeasurementUnit) {
        if display == self.display {
            return;
        }
        self.display = display;
        if !self.explicit
            && self.exact == self.original
            && (self.exact.is_some() || self.text.is_empty())
            && let Ok(text) = Self::display_text(self.quantity, display, self.original)
        {
            self.text = text;
            self.unit = display;
            self.exact = self.original;
        }
    }

    pub(super) fn dirty(&self) -> bool {
        if self.text.is_empty() {
            return self.original.is_some();
        }
        !self.parsed().is_ok_and(|(si, _)| Some(si) == self.original)
    }

    fn restore(&mut self) -> Result<(), NumericEditError> {
        self.text = Self::display_text(self.quantity, self.display, self.original)?;
        self.unit = self.display;
        self.exact = self.original;
        self.explicit = false;
        Ok(())
    }

    pub(super) fn summary_value(&self, l: StudioShellLocale, original: bool) -> String {
        let value = if original {
            self.original
        } else if self.text.is_empty() {
            None
        } else {
            let Ok(value) = self.required() else {
                return tr(l, "输入无效", "Invalid input").into();
            };
            Some(value)
        };
        let Some(value) = value else {
            return match self.quantity {
                QuantityKind::AbsolutePressure => tr(l, "沿用入口", "Inherit inlet"),
                _ if original => tr(l, "未指定", "Unspecified"),
                _ => tr(l, "待填写", "Required"),
            }
            .into();
        };
        // Compare both sides in the same unit without rounding away small edits.
        match Self::display_text(self.quantity, self.display, Some(value)) {
            Ok(text) => format!("{text} {}", self.display.definition().symbol),
            Err(error) => l.numeric_error(&error).to_string(),
        }
    }

    pub(super) fn required(&self) -> RfResult<f64> {
        let (value, _) = self
            .parsed()
            .map_err(|error| RfError::invalid_input(error.to_string()))?;
        if !self.in_range(value) {
            return Err(RfError::invalid_input("PR76 input is out of range"));
        }
        Ok(value)
    }

    pub(super) fn optional(&self) -> RfResult<Option<f64>> {
        if self.text.is_empty() {
            Ok(None)
        } else {
            self.required().map(Some)
        }
    }

    fn in_range(&self, value: f64) -> bool {
        match self.quantity {
            QuantityKind::MoleFraction => (0.0..=1.0).contains(&value),
            QuantityKind::Power => value.is_finite(),
            _ => value > 0.0 && value.is_finite(),
        }
    }

    pub(super) fn render_applied(&self, ui: &mut egui::Ui, l: StudioShellLocale) {
        let Some(value) = self.original else {
            return;
        };
        match rf_ui::format_quantity(value, self.quantity, self.display) {
            Ok(text) => {
                ui.small(format!("{} {text}", tr(l, "已应用", "Applied")));
            }
            Err(error) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    l.numeric_error(&NumericEditError::Conversion(error)),
                );
            }
        }
    }

    pub(super) fn render(
        &mut self,
        ui: &mut egui::Ui,
        l: StudioShellLocale,
        label: &str,
        optional: bool,
        keys: &mut FieldKeys,
    ) {
        let hint = if optional {
            tr(l, "沿用入口", "Inherit inlet")
        } else {
            tr(l, "必填", "Required")
        };
        let label_id = ui.label(label).id;
        let mut failure = None;
        ui.horizontal_wrapped(|ui| {
            let width = (ui.available_width() - 105.0).clamp(72.0, 220.0);
            let popup = ui.memory(|m| m.any_popup_open());
            let id = ui.make_persistent_id(("value", self.explicit.then_some(self.unit)));
            let (response, changed) = keys.edit(
                ui,
                id,
                self.quantity == QuantityKind::Power,
                &mut self.text,
                |ui, text| {
                    let edit = egui::TextEdit::singleline(text)
                        .id(id)
                        .desired_width(width)
                        .hint_text(hint);
                    ui.add(edit).labelled_by(label_id)
                },
            );
            let focus = match keys.focus {
                Some(Focus::Edited) => self.dirty(),
                Some(Focus::Duty) => self.quantity == QuantityKind::Power,
                Some(Focus::Pressure) => self.quantity == QuantityKind::AbsolutePressure,
                Some(Focus::Temperature) => self.quantity == QuantityKind::AbsoluteTemperature,
                Some(Focus::Missing) => !optional && self.required().is_err(),
                None => false,
            };
            if focus {
                response.request_focus();
                if keys.focus == Some(Focus::Duty) {
                    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(self.text.chars().count()),
                        )));
                    state.store(ui.ctx(), id);
                }
                response.scroll_to_me(Some(egui::Align::Center));
                keys.focus = None;
            }
            if changed {
                self.edited();
            }
            let cancel_text = keys.cancel(ui, &response, popup);
            let choices = self
                .quantity
                .definition()
                .units
                .iter()
                .map(|u| (*u, u.definition().symbol))
                .collect::<Vec<_>>();
            let choice = choice_selector(
                ui,
                "input-unit",
                &format!("{} {}", label, tr(l, "输入单位", "input unit")),
                self.unit,
                &choices,
            );
            if cancel_text || keys.cancel(ui, &choice.response, popup) {
                failure = self.restore().err();
                egui::text_edit::TextEditState::default().store(ui.ctx(), id);
            } else if let Some(selected) = choice.inner
                && let Err(e) = self.select(selected)
            {
                failure = Some(e);
            }
        });
        match self.parsed() {
            Ok((value, _)) if !self.in_range(value) => {
                let msg = match self.quantity {
                    QuantityKind::MoleFraction => tr(
                        l,
                        "摩尔分率应在 0 到 1 之间。",
                        "Mole fraction must be between 0 and 1.",
                    ),
                    QuantityKind::Power => tr(l, "请输入有限数值。", "Enter a finite value."),
                    _ => tr(
                        l,
                        "换算到 SI 后必须大于零。",
                        "Value in SI must be positive.",
                    ),
                };
                ui.colored_label(ui.visuals().error_fg_color, msg);
                failure = None;
            }
            Err(e) if !self.text.is_empty() || (!optional && self.original.is_some()) => {
                failure = Some(e)
            }
            _ => {}
        }
        if let Some(error) = failure {
            ui.colored_label(ui.visuals().error_fg_color, l.numeric_error(&error));
        }
        if self.unit != self.display {
            if let Ok((si, _)) = self.parsed()
                && let Err(error) = Self::display_text(self.quantity, self.display, Some(si))
            {
                ui.colored_label(ui.visuals().error_fg_color, l.numeric_error(&error));
            } else {
                ui.small(format!(
                    "{} {}",
                    tr(l, "应用后显示", "Display after apply"),
                    self.display.definition().symbol
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rf_types::units::MeasurementUnit::*;

    #[test]
    fn power_switches_preserve_exact_watts_and_the_sign_of_the_draft() {
        let original = 65534.123456789_f64;
        assert_ne!((original / 1000.0) * 1000.0, original);
        let mut duty = Field::new(QuantityKind::Power, Watt, Some(original)).unwrap();
        for _ in 0..10 {
            duty.select(Kilowatt).unwrap();
            assert_eq!(duty.required().unwrap().to_bits(), original.to_bits());
            assert!(!duty.dirty());
            duty.select(Watt).unwrap();
        }
        duty.replace("-65534.123456789");
        duty.select(Kilowatt).unwrap();
        assert_eq!(duty.required().unwrap().to_bits(), (-original).to_bits());
        duty.select(Watt).unwrap();
        assert_eq!(duty.text, "-65534.123456789");
        assert!(duty.dirty());
    }

    #[test]
    fn power_suffixes_are_checked_before_overwriting_text_or_switching_units() {
        let mut duty = Field::new(QuantityKind::Power, Watt, Some(40_000.0)).unwrap();
        for raw in ["40 kW", "40000 W"] {
            duty.replace(raw);
            assert_eq!(duty.required().unwrap(), 40_000.0);
            assert!(!duty.dirty());
        }
        duty.select(Kilowatt).unwrap();
        for raw in [
            "1e-", "1e308 kW", "NaN", "inf", "40 KW", "3 kWh", "3 J/mol", "40000 W",
        ] {
            duty.replace(raw);
            assert!(duty.required().is_err(), "{raw}");
            assert!(duty.dirty());
            let before = duty.clone();
            assert!(duty.select(Watt).is_err());
            assert_eq!(duty, before);
            assert_eq!(duty.unit, Kilowatt);
        }
        duty.replace("0");
        assert_eq!(duty.required().unwrap(), 0.0);
        duty.replace("-2.5 kW");
        assert_eq!(duty.required().unwrap(), -2500.0);
    }

    #[test]
    fn unit_switches_keep_exact_si_and_never_relabel_partial_input() {
        let value = 301.1234567891234;
        let mut t = Field::new(QuantityKind::AbsoluteTemperature, Kelvin, Some(value)).unwrap();
        for _ in 0..10 {
            t.select(Celsius).unwrap();
            t.select(Kelvin).unwrap();
        }
        assert_eq!(t.required().unwrap(), value);
        assert!(!t.dirty());
        t.text = "1e-".into();
        t.exact = None;
        let before = t.clone();
        assert!(t.select(Celsius).is_err());
        assert_eq!(t, before);
        t.refresh(Celsius);
        assert_eq!(t.unit, Kelvin);
        assert_eq!(t.text, "1e-");
        assert!(t.required().is_err());
    }

    #[test]
    fn valid_draft_keeps_its_raw_unit_on_display_change_and_full_si_on_input_change() {
        let mut t = Field::new(QuantityKind::AbsoluteTemperature, Kelvin, Some(300.0)).unwrap();
        t.text = "1e-15".into();
        t.edited();
        t.refresh(Celsius);
        assert_eq!(t.text, "1e-15");
        assert_eq!(t.unit, Kelvin);
        let bits = t.required().unwrap().to_bits();
        for _ in 0..10 {
            t.select(Celsius).unwrap();
            // Directly reparsing the rendered Celsius value would give 0 K.
            assert_eq!(t.text, "-273.15");
            assert_eq!(t.required().unwrap().to_bits(), bits);
            t.select(Kelvin).unwrap();
        }
        assert_eq!(t.required().unwrap().to_bits(), bits);
        assert!(t.dirty());
    }

    #[test]
    fn blank_pressure_stays_absent_and_explicit_unit_rejects_conflicting_suffix() {
        let mut p = Field::new(QuantityKind::AbsolutePressure, Pascal, None).unwrap();
        p.select(Bar).unwrap();
        assert_eq!(p.optional().unwrap(), None);
        p.text = "2 MPa".into();
        assert!(p.optional().is_err());
        p.text = "20".into();
        assert_eq!(p.optional().unwrap(), Some(2_000_000.0));
        p.select(Megapascal).unwrap();
        assert_eq!(p.text, "2");
    }

    #[test]
    fn suffix_selects_a_draft_unit_and_out_of_range_text_cannot_be_relabelled() {
        let mut t = Field::new(QuantityKind::AbsoluteTemperature, Celsius, None).unwrap();
        t.text = "300 K".into();
        t.edited();
        assert_eq!(t.unit, Kelvin);
        t.text = "301".into();
        t.edited();
        assert_eq!(t.required().unwrap(), 301.0);
        t.text = "-5".into();
        t.edited();
        let before = t.clone();
        assert!(t.select(Celsius).is_err());
        assert_eq!(t, before);
    }
}
