import aiv/colors.{type Colors}

/// One choice in the style of a part. All lengths are in rem.
pub type Style {
  On(Colors)
  Bold
  Padding(Float)
  Round(Float)
  Row(Float)
  Grid(least: Float, gap: Float)
  /// Scroll horizontally when the contents are wider than this part.
  Scroll
  /// Any other declarations, as a stylesheet has them: "gap: 12px; padding: 0 24px".
  Css(String)
  /// These styles too while this holds, as a stylesheet says it: ":hover", "::before" or
  /// "@media (max-width: 40rem)".
  When(String, List(Style))
  /// Steps of an animation: Moves("200ms ease-out", [#("from", [Css("opacity: 0")])]).
  /// Whoever asks for less motion sees none.
  Moves(String, List(#(String, List(Style))))
  /// A font file of static/, for Css to name: "font-family: Archivo; src: url('/archivo.woff2')".
  Face(String)
}
