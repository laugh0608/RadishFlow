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
        if self.quantity == QuantityKind::MoleFraction {
            (0.0..=1.0).contains(&value)
        } else {
            value > 0.0 && value.is_finite()
        }
    }

    pub(super) fn render(
        &mut self,
        ui: &mut egui::Ui,
        l: StudioShellLocale,
        label: &str,
        optional: bool,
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
            let edit = egui::TextEdit::singleline(&mut self.text)
                .id_salt(("value", self.explicit.then_some(self.unit)))
                .desired_width(width)
                .hint_text(hint);
            if ui.add(edit).labelled_by(label_id).changed() {
                self.edited();
            }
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
            if let Some(selected) = choice.inner
                && let Err(e) = self.select(selected)
            {
                failure = Some(e);
            }
        });
        match self.parsed() {
            Ok((value, _)) if !self.in_range(value) => {
                let msg = if self.quantity == QuantityKind::MoleFraction {
                    tr(
                        l,
                        "摩尔分率应在 0 到 1 之间。",
                        "Mole fraction must be between 0 and 1.",
                    )
                } else {
                    tr(
                        l,
                        "换算到 SI 后必须大于零。",
                        "Value in SI must be positive.",
                    )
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
