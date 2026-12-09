"""Generate proposed TP split expectations from the frozen binary golden inputs."""

import json
from fractions import Fraction
from pathlib import Path


REFERENCE_TEMPERATURE_K = Fraction.from_float(298.15)
GOLDEN_DIRECTORY = Path(__file__).resolve().parents[2] / "flash-golden"


def vapor_fraction(composition, ratios):
    z1, z2 = composition
    k1, k2 = ratios
    d1, d2 = k1 - 1, k2 - 1
    if (not z1 or not d1) and (not z2 or not d2):
        raise ValueError("all components present have K = 1")
    bubble_residual = z1 * d1 + z2 * d2
    if bubble_residual <= 0:
        return Fraction(0)
    dew_residual = z1 * d1 / k1 + z2 * d2 / k2
    if dew_residual >= 0:
        return Fraction(1)
    return -bubble_residual / ((z1 + z2) * d1 * d2)


def normalized(values):
    total = sum(values)
    return [value / total for value in values]


def enthalpy(composition, heat_capacities, temperature_difference):
    return sum(x * cp for x, cp in zip(composition, heat_capacities)) * temperature_difference


def split_expectations(case):
    components = case["components"]
    z = tuple(map(Fraction, case["overallMoleFractions"]))
    ratios = tuple(map(Fraction, case["expectedKValues"]))
    if len(components) != 2 or len(z) != 2 or len(ratios) != 2:
        raise ValueError("the closed-form reference requires exactly two components")
    if min(z) < 0 or sum(z) <= 0 or min(ratios) <= 0:
        raise ValueError("invalid composition or K values")

    beta = vapor_fraction(z, ratios)
    liquid = 1 - beta
    x = normalized([zi / (liquid + beta * ki) for zi, ki in zip(z, ratios)])
    y = normalized([xi * ki for xi, ki in zip(x, ratios)])
    delta_t = Fraction(case["temperatureK"]) - REFERENCE_TEMPERATURE_K
    liquid_cp = [Fraction(component["liquidHeatCapacityJPerMolK"]) for component in components]
    vapor_cp = [Fraction(component["vaporHeatCapacityJPerMolK"]) for component in components]
    liquid_enthalpy = enthalpy(x, liquid_cp, delta_t)
    vapor_enthalpy = enthalpy(y, vapor_cp, delta_t)
    return {
        "expectedVaporFraction": float(beta),
        "expectedOverallMolarEnthalpyJPerMol": float(liquid * liquid_enthalpy + beta * vapor_enthalpy),
        "expectedLiquidMoleFractions": list(map(float, x)) if liquid else None,
        "expectedLiquidMolarEnthalpyJPerMol": float(liquid_enthalpy) if liquid else None,
        "expectedVaporMoleFractions": list(map(float, y)) if beta else None,
        "expectedVaporMolarEnthalpyJPerMol": float(vapor_enthalpy) if beta else None,
    }


def main():
    expectations = {}
    for path in sorted(GOLDEN_DIRECTORY.glob("*.json")):
        try:
            expectations[path.name] = split_expectations(json.loads(path.read_text(encoding="utf-8")))
        except ValueError as exc:
            raise SystemExit(f"{path.name}: {exc}") from exc
    print(json.dumps(expectations, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
