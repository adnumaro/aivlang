/// A background and the text on it, with an optional second pair.
pub type Colors {
  Colors(fill: String, text: String, night: Night)
}

/// Whether a request for a dark theme selects a different pair.
pub type Night {
  OnePair
  Dark(fill: String, text: String)
}

/// Keep the same pair for either preference.
pub fn pair(fill: String, text: String) -> Colors {
  Colors(fill, text, OnePair)
}

/// Give this set a pair for a dark theme.
pub fn dark(colors: Colors, fill: String, text: String) -> Colors {
  Colors(..colors, night: Dark(fill, text))
}
