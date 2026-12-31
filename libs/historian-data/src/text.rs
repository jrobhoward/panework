/// A value as people read it: with five digits at most, unless there are more in front of the point.
#[must_use]
pub fn number(value: f64) -> String {
    let digits = value.abs().max(1.0).log10().floor();
    let decimals = [4, 3, 2, 1].into_iter().zip([0.0, 1.0, 2.0, 3.0]);
    let decimals = decimals.clone().find(|(_, before)| digits <= *before);
    let decimals = decimals.map_or(0, |(decimals, _)| decimals);
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    let text = if text == "-0" { "0" } else { text };
    text.to_owned()
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod text_tests;
