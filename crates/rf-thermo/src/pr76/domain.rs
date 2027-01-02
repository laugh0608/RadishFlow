//! Declared PR76 applicability applies to all records in the assembled model,
//! including explicit-zero pairs and components with zero mole fraction.

use std::ops::RangeInclusive;

use rf_types::{ComponentId, RfError, RfResult};

use super::{Pr76Eos, Pr76ParameterSet, ValidityDomain};

impl Pr76ParameterSet {
    /// Pure component or canonical binary pair IDs and their source declaration.
    pub fn validity_domains(
        &self,
    ) -> impl Iterator<Item = (&ComponentId, Option<&ComponentId>, &ValidityDomain)> {
        self.components()
            .iter()
            .map(|c| (&c.id, None, &c.validity_domain))
            .chain(
                self.binary_interactions().iter().map(|(pair, entry)| {
                    (pair.first(), Some(pair.second()), entry.validity_domain())
                }),
            )
    }

    pub(super) fn common_validity_domain(&self) -> ValidityDomain {
        let mut common = ValidityDomain::undeclared();
        for (_, _, domain) in self.validity_domains() {
            intersect(&mut common.temperature_range_k, &domain.temperature_range_k);
            intersect(&mut common.pressure_range_pa, &domain.pressure_range_pa);
        }
        common
    }
}

fn intersect(common: &mut Option<RangeInclusive<f64>>, declared: &Option<RangeInclusive<f64>>) {
    if let Some(declared) = declared {
        *common = Some(match common {
            Some(current) => {
                current.start().max(*declared.start())..=current.end().min(*declared.end())
            }
            None => declared.clone(),
        });
    }
}

impl Pr76Eos {
    /// Check a required temperature, including both endpoints of each declaration.
    pub fn validate_temperature_k(&self, temperature_k: f64) -> RfResult<()> {
        if !temperature_k.is_finite() || temperature_k <= 0.0 {
            return Err(RfError::invalid_input(
                "temperature must be a finite value greater than zero kelvin",
            )
            .with_diagnostic_code("thermo.pr76.invalid_state"));
        }
        if self
            .common_validity_domain()
            .contains_temperature_k(temperature_k)
            == Some(false)
        {
            return Err(self.domain_error(temperature_k, "temperature", "K", |d| {
                d.temperature_range_k.as_ref()
            }));
        }
        Ok(())
    }

    /// Check a required pressure before TP or a pressure-specified search.
    pub fn validate_pressure_pa(&self, pressure_pa: f64) -> RfResult<()> {
        if !pressure_pa.is_finite() || pressure_pa <= 0.0 {
            return Err(RfError::invalid_input(
                "pressure must be a finite value greater than zero pascal",
            )
            .with_diagnostic_code("thermo.pr76.invalid_state"));
        }
        if self
            .common_validity_domain()
            .contains_pressure_pa(pressure_pa)
            == Some(false)
        {
            return Err(self.domain_error(pressure_pa, "pressure", "Pa", |d| {
                d.pressure_range_pa.as_ref()
            }));
        }
        Ok(())
    }

    // Traverse records only on failure. Report a real declaration, never a
    // synthetic range formed from limits on two different records.
    fn domain_error(
        &self,
        value: f64,
        axis: &str,
        unit: &str,
        range: fn(&ValidityDomain) -> Option<&RangeInclusive<f64>>,
    ) -> RfError {
        let (first, second, limits) = self
            .parameters()
            .validity_domains()
            .find_map(|(first, second, domain)| {
                let limits = range(domain)?;
                (!limits.contains(&value)).then_some((first, second, limits))
            })
            .expect("outside the intersection implies outside at least one declaration");
        let subject = match second {
            Some(id) => format!("binary pair ({first}, {id})"),
            None => format!("component {first}"),
        };
        let error = RfError::thermo(format!(
            "PR76 EOS {axis} {value} {unit} outside declared range [{}, {}] {unit} for {subject}",
            limits.start(),
            limits.end()
        ))
        .with_diagnostic_code("thermo.pr76.invalid_state")
        .with_related_component_id(first.clone());
        match second {
            Some(id) => error.with_related_component_id(id.clone()),
            None => error,
        }
    }
}
