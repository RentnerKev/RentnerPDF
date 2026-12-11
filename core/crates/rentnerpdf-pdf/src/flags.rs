//! A declarative macro for sets of bit flags, shared with `rentnerpdf-interpret`.

#[cfg(test)]
mod tests;

/// Defines a set of bit flags over an unsigned integer.
///
/// The struct gets one associated constant per flag, `empty`, `all`, `bits`,
/// `from_bits_truncate`, `is_empty`, `contains`, `insert`, `remove`, `set`, the
/// operators `|`, `|=`, `&` and `&=`, and a `Debug` that lists the names of the
/// set flags, like `Name(A | B)`, `Name(A | 0x10)` for unknown bits and
/// `Name(0x0)` when empty. Further derives go on the struct, but not `Debug`.
///
/// ```
/// rentnerpdf_pdf::flags! {
///     #[derive(Clone, Copy, PartialEq, Eq)]
///     pub struct Parts: u8 {
///         const PAGE = 1 << 0;
///         const ANNOTATIONS = 1 << 1;
///     }
/// }
///
/// let parts = Parts::PAGE | Parts::ANNOTATIONS;
/// assert!(parts.contains(Parts::PAGE));
/// assert_eq!(parts, Parts::all());
/// assert_eq!(format!("{parts:?}"), "Parts(PAGE | ANNOTATIONS)");
/// ```
#[macro_export]
macro_rules! flags {
    (
        $(#[$outer:meta])*
        $vis:vis struct $name:ident: $bits:ty {
            $(
                $(#[$inner:meta])*
                const $flag:ident = $value:expr;
            )+
        }
    ) => {
        $(#[$outer])*
        $vis struct $name($bits);

        #[allow(dead_code)]
        impl $name {
            $(
                $(#[$inner])*
                pub const $flag: Self = Self($value);
            )+

            /// The set without any flag.
            #[inline]
            pub const fn empty() -> Self {
                Self(0)
            }

            /// The set of every defined flag.
            #[inline]
            pub const fn all() -> Self {
                Self(0 $(| $value)+)
            }

            /// The raw bits.
            #[inline]
            pub const fn bits(&self) -> $bits {
                self.0
            }

            /// The flags of `bits`, dropping bits no flag defines.
            #[inline]
            pub const fn from_bits_truncate(bits: $bits) -> Self {
                Self(bits & Self::all().0)
            }

            /// Whether no flag is set.
            #[inline]
            pub const fn is_empty(&self) -> bool {
                self.0 == 0
            }

            /// Whether every flag of `other` is set.
            #[inline]
            pub const fn contains(&self, other: Self) -> bool {
                self.0 & other.0 == other.0
            }

            /// Sets the flags of `other`.
            #[inline]
            pub fn insert(&mut self, other: Self) {
                self.0 |= other.0;
            }

            /// Clears the flags of `other`.
            #[inline]
            pub fn remove(&mut self, other: Self) {
                self.0 &= !other.0;
            }

            /// Sets or clears the flags of `other`.
            #[inline]
            pub fn set(&mut self, other: Self, value: bool) {
                if value {
                    self.insert(other);
                } else {
                    self.remove(other);
                }
            }
        }

        impl ::core::ops::BitOr for $name {
            type Output = Self;

            #[inline]
            fn bitor(self, other: Self) -> Self {
                Self(self.0 | other.0)
            }
        }

        impl ::core::ops::BitOrAssign for $name {
            #[inline]
            fn bitor_assign(&mut self, other: Self) {
                self.0 |= other.0;
            }
        }

        impl ::core::ops::BitAnd for $name {
            type Output = Self;

            #[inline]
            fn bitand(self, other: Self) -> Self {
                Self(self.0 & other.0)
            }
        }

        impl ::core::ops::BitAndAssign for $name {
            #[inline]
            fn bitand_assign(&mut self, other: Self) {
                self.0 &= other.0;
            }
        }

        impl ::core::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.write_str(concat!(stringify!($name), "("))?;
                if self.0 == 0 {
                    f.write_str("0x0")?;
                } else {
                    let mut remaining = self.0;
                    let mut separator = "";
                    $(
                        // A flag is listed when all its bits are set and some
                        // are not yet covered by an earlier flag.
                        if $value & self.0 == $value && $value & remaining != 0 {
                            f.write_str(separator)?;
                            f.write_str(stringify!($flag))?;
                            remaining &= !$value;
                            separator = " | ";
                        }
                    )+
                    if remaining != 0 {
                        write!(f, "{separator}{remaining:#x}")?;
                    }
                }
                f.write_str(")")
            }
        }
    };
}
