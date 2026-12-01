//! Public theme options: app stylesheets, JS overrides and the root font size.

/// The selector whose custom properties override `:root` ones in app CSS,
/// unless a stylesheet names its own scopes (D-22).
pub const DEFAULT_THEME_SCOPE: &str = ".rentner-pdf";

/// An app theme on top of the built-in one (D-22).
///
/// Override order: Tailwind's default theme → `@rentnerkev/pdf/tailwind.css`
/// → paper values for the shared `--rentner-*` tokens → the stylesheets'
/// `@theme` variables → their `:root` custom properties → their scope
/// selectors' custom properties → [`ThemeOptions::variables`].
///
/// ```
/// use rentnerpdf::{Engine, EngineOptions, ThemeOptions, ThemeStylesheet};
///
/// let theme = ThemeOptions {
///     stylesheets: vec![ThemeStylesheet::new("@theme { --color-brand: #0f766e; }")],
///     variables: vec![("--spacing-page".into(), "15mm".into())],
///     ..ThemeOptions::default()
/// };
/// let engine = Engine::new(EngineOptions { theme, ..EngineOptions::default() })?;
/// assert!(engine.theme_warnings().is_empty());
/// # Ok::<(), rentnerpdf::Error>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThemeOptions {
    /// App stylesheets, for example a Tailwind CSS entry, in order.
    pub stylesheets: Vec<ThemeStylesheet>,
    /// Custom properties applied after every stylesheet, like declarations
    /// in a final `@theme` block that also beat `:root` and scope tokens:
    /// `("--color-brand", "#0f766e")`. `initial` removes a variable,
    /// `("--color-*", "initial")` a namespace.
    pub variables: Vec<(String, String)>,
    /// Root font size in CSS pixels (`rem` and the default text size);
    /// `None` keeps the browser default of 16 px.
    pub root_font_size: Option<f32>,
}

impl ThemeOptions {
    /// Whether these options leave the built-in theme unchanged.
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.stylesheets.is_empty() && self.variables.is_empty() && self.root_font_size.is_none()
    }
}

/// One app stylesheet of a [`ThemeOptions`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeStylesheet {
    /// The CSS text. `@import` statements are not followed; the TypeScript
    /// helper `themeFromCssFile()` reads imported files as stylesheets of
    /// their own.
    pub css: String,
    /// Selectors whose custom properties override `:root` ones, compared
    /// with collapsed whitespace, for example `.rentner-pdf`.
    pub scopes: Vec<String>,
    /// Where the CSS came from, such as a file path; warnings use it as
    /// their path instead of `theme.stylesheets[<index>]`.
    pub source: Option<String>,
}

impl ThemeStylesheet {
    /// A stylesheet with the [default scope](DEFAULT_THEME_SCOPE).
    #[must_use]
    pub fn new(css: impl Into<String>) -> Self {
        Self {
            css: css.into(),
            scopes: vec![DEFAULT_THEME_SCOPE.to_owned()],
            source: None,
        }
    }

    /// Replaces the scope selectors.
    #[must_use]
    pub fn with_scopes<S: Into<String>>(mut self, scopes: impl IntoIterator<Item = S>) -> Self {
        self.scopes = scopes.into_iter().map(Into::into).collect();
        self
    }

    /// Names where the CSS came from, for warning paths.
    #[must_use]
    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }
}
