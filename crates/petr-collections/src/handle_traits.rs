//! The traits of a handle do not depend on the value it stands for, as derived ones would.

/// `Copy`, `Clone`, `PartialEq`, `Eq` and `Debug` over the named fields, and `Hash` over those
/// before the semicolon, which are enough to tell handles apart.
macro_rules! handle_traits {
    ([$($generics:tt)*] $name:ident<$($arg:ident),*>:
     $($id:ident),*; $($field:ident),*) => {
        impl<$($generics)*> Copy for $name<$($arg),*> {}

        impl<$($generics)*> Clone for $name<$($arg),*> {
            fn clone(&self) -> Self {
                *self
            }
        }

        impl<$($generics)*> PartialEq for $name<$($arg),*> {
            fn eq(&self, other: &Self) -> bool {
                $(self.$id == other.$id)&&* $(&& self.$field == other.$field)*
            }
        }

        impl<$($generics)*> Eq for $name<$($arg),*> {}

        impl<$($generics)*> core::hash::Hash for $name<$($arg),*> {
            fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
                $(self.$id.hash(state);)*
            }
        }

        impl<$($generics)*> core::fmt::Debug for $name<$($arg),*> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.debug_struct(stringify!($name))
                    $(.field(stringify!($id), &self.$id))*
                    $(.field(stringify!($field), &self.$field))*
                    .finish()
            }
        }
    };
}

pub(crate) use handle_traits;
