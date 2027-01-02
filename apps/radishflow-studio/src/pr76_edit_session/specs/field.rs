//! Input units are transient. A unit switch redraws the exact SI candidate,
//! never a reparsed rounded display string, and cannot relabel invalid text.
use rf_types::{
    RfError, RfResult,
    units::{MeasurementUnit, QuantityKind, from_canonical},
};
use rf_ui::{InputUnitOrigin, NumericEditError, NumericParseOutcome, parse_numeric_input};

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    quantity: QuantityKind,
    display: MeasurementUnit,
    unit: MeasurementUnit,
    original: Option<f64>,
    text: String,
    exact: Option<f64>,
    explicit: bool,
}

impl Field {
    pub fn new(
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

    pub fn quantity(&self) -> QuantityKind {
        self.quantity
    }

    pub fn display_unit(&self) -> MeasurementUnit {
        self.display
    }

    pub fn input_unit(&self) -> MeasurementUnit {
        self.unit
    }

    pub fn explicit_unit(&self) -> Option<MeasurementUnit> {
        self.explicit.then_some(self.unit)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn original(&self) -> Option<f64> {
        self.original
    }

    pub fn format_for_display(&self, si: f64) -> Result<String, NumericEditError> {
        Self::display_text(self.quantity, self.display, Some(si))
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
            None => {
                Self::check_unit(q, unit)?;
                Ok(String::new())
            }
        }
    }

    // Even an absent value needs a compatible unit. Use the converter's own
    // quantity and context checks without assigning a default to the field.
    fn check_unit(q: QuantityKind, unit: MeasurementUnit) -> Result<(), NumericEditError> {
        from_canonical(0.0, q, unit)
            .map(|_| ())
            .map_err(NumericEditError::Conversion)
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

    pub fn select(&mut self, unit: MeasurementUnit) -> Result<(), NumericEditError> {
        self.select_unit(unit, self.original.is_none())
    }

    /// A cleared optional pressure can still change units while inheriting
    /// its inlet value. Do not restore the old explicit pressure.
    pub fn select_optional(&mut self, unit: MeasurementUnit) -> Result<(), NumericEditError> {
        self.select_unit(unit, true)
    }

    fn select_unit(
        &mut self,
        unit: MeasurementUnit,
        allow_empty: bool,
    ) -> Result<(), NumericEditError> {
        let candidate = if self.text.is_empty() && allow_empty {
            None
        } else {
            Some(self.candidate()?)
        };
        let text = Self::display_text(self.quantity, unit, candidate)?;
        self.unit = unit;
        self.text = text;
        self.exact = candidate;
        self.explicit = true;
        Ok(())
    }

    pub fn replace(&mut self, text: &str) {
        text.clone_into(&mut self.text);
        self.edited();
    }

    /// Edit in place without cloning the whole buffer on every draw. The host
    /// supplies only committed edits and reports whether it changed the text.
    pub fn edit_text<T>(&mut self, edit: impl FnOnce(&mut String) -> (T, bool)) -> (T, bool) {
        let (response, changed) = edit(&mut self.text);
        if changed {
            self.edited();
        }
        (response, changed)
    }

    fn edited(&mut self) {
        self.exact = None;
        // A pasted suffix selects the draft unit. Further edits without a
        // suffix use that unit even if the project display changes.
        if let Ok((_, unit)) = self.parsed() {
            self.unit = unit;
        }
    }

    pub fn refresh(&mut self, display: MeasurementUnit) -> Result<(), NumericEditError> {
        if display == self.display {
            return Ok(());
        }
        if !self.explicit
            && self.exact == self.original
            && (self.exact.is_some() || self.text.is_empty())
        {
            self.text = Self::display_text(self.quantity, display, self.original)?;
            self.unit = display;
            self.exact = self.original;
        } else {
            Self::check_unit(self.quantity, display)?;
        }
        self.display = display;
        Ok(())
    }

    pub fn dirty(&self) -> bool {
        if self.text.is_empty() {
            return self.original.is_some();
        }
        !self.parsed().is_ok_and(|(si, _)| Some(si) == self.original)
    }

    pub fn restore(&mut self) -> Result<(), NumericEditError> {
        self.text = Self::display_text(self.quantity, self.display, self.original)?;
        self.unit = self.display;
        self.exact = self.original;
        self.explicit = false;
        Ok(())
    }

    /// Return a validated SI value, retaining the distinction between a
    /// syntax or conversion error and a value outside the field's range.
    pub fn candidate(&self) -> Result<f64, NumericEditError> {
        let (value, _) = self.parsed()?;
        if !self.in_range(value) {
            return Err(NumericEditError::Rejected(RfError::invalid_input(
                "PR76 input is out of range",
            )));
        }
        Ok(value)
    }

    pub fn required(&self) -> RfResult<f64> {
        self.candidate().map_err(|error| match error {
            NumericEditError::Rejected(source) => source,
            other => RfError::invalid_input(other.to_string()),
        })
    }

    pub fn optional(&self) -> RfResult<Option<f64>> {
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
        t.replace("1e-");
        let before = t.clone();
        assert!(t.select(Celsius).is_err());
        assert_eq!(t, before);
        t.refresh(Celsius).unwrap();
        assert_eq!(t.unit, Kelvin);
        assert_eq!(t.text, "1e-");
        assert!(t.required().is_err());
    }

    #[test]
    fn valid_draft_keeps_its_raw_unit_on_display_change_and_full_si_on_input_change() {
        let mut t = Field::new(QuantityKind::AbsoluteTemperature, Kelvin, Some(300.0)).unwrap();
        t.replace("1e-15");
        t.refresh(Celsius).unwrap();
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
        p.replace("2 MPa");
        assert!(p.optional().is_err());
        p.replace("20");
        assert_eq!(p.optional().unwrap(), Some(2_000_000.0));
        p.select(Megapascal).unwrap();
        assert_eq!(p.text, "2");
    }

    #[test]
    fn suffix_selects_a_draft_unit_and_out_of_range_text_cannot_be_relabelled() {
        let mut t = Field::new(QuantityKind::AbsoluteTemperature, Celsius, None).unwrap();
        t.replace("300 K");
        assert_eq!(t.unit, Kelvin);
        t.replace("301");
        assert_eq!(t.required().unwrap(), 301.0);
        t.replace("-5");
        let before = t.clone();
        assert!(t.select(Celsius).is_err());
        assert_eq!(t, before);
    }

    #[test]
    fn incompatible_units_cannot_change_empty_applied_or_edited_fields() {
        let quantity = QuantityKind::AbsolutePressure;
        for original in [None, Some(2_000_000.0)] {
            assert!(Field::new(quantity, Watt, original).is_err());
            let mut p = Field::new(quantity, Pascal, original).unwrap();
            for raw in [None, Some("20 bar"), Some("1e-")] {
                if let Some(raw) = raw {
                    p.replace(raw);
                }
                let before = p.clone();
                assert!(p.select(Kilowatt).is_err());
                assert_eq!(p, before);
                assert!(p.refresh(Watt).is_err());
                assert_eq!(p, before);
            }
            p.refresh(Bar).unwrap();
            assert_eq!(p.text(), "1e-");
            p.restore().unwrap();
            assert_eq!(p.input_unit(), Bar);
            assert_eq!(p.optional().unwrap(), original);
            assert!(!p.dirty());
        }
    }

    #[test]
    fn an_idle_editor_keeps_exact_si_until_text_is_committed() {
        let mut duty = Field::new(QuantityKind::Power, Watt, Some(65534.123456789)).unwrap();
        duty.select(Kilowatt).unwrap();
        let before = duty.clone();
        let (_, changed) = duty.edit_text(|_| ((), false));
        assert!(!changed);
        assert_eq!(duty, before);
        let (_, changed) = duty.edit_text(|text| {
            "40".clone_into(text);
            ((), true)
        });
        assert!(changed);
        assert_eq!(duty.required().unwrap(), 40_000.0);
        duty.restore().unwrap();
        assert_eq!(duty.input_unit(), Watt);
        assert_eq!(duty.required().unwrap(), 65534.123456789);
        assert!(!duty.dirty());
    }
}
