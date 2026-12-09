#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Conversion {
    String,
    NullableString,
    Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Parameter {
    name: &'static str,
    required: bool,
    conversion: Conversion,
}

impl Parameter {
    pub(super) const fn new(name: &'static str, required: bool, conversion: Conversion) -> Self {
        Self {
            name,
            required,
            conversion,
        }
    }

    pub(crate) fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) fn conversion(&self) -> Conversion {
        self.conversion
    }
}

#[derive(Debug)]
pub(crate) struct Method {
    params: &'static [Parameter],
}

impl Method {
    pub(super) const fn new(params: &'static [Parameter]) -> Self {
        Self { params }
    }

    pub(crate) fn params(&self) -> &'static [Parameter] {
        self.params
    }

    pub(crate) fn minimum_params(&self) -> usize {
        self.params
            .iter()
            .rposition(|parameter| parameter.required)
            .map_or(0, |index| index + 1)
    }

    pub(crate) fn maximum_params(&self) -> usize {
        self.params.len()
    }
}

include!(concat!(env!("OUT_DIR"), "/rpc_cli_params.rs"));

pub(crate) fn get(name: &str) -> Option<&'static Method> {
    METHODS.get(name)
}

#[cfg(test)]
mod tests;
