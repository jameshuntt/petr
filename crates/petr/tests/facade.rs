//! The facade gives each crate under its module, and the types are the crates' own.

use petr::core::{LowTagLayout, TaggedNonNull};

/// The path through the facade and the path at its root name one type.
#[test]
fn the_core_is_at_the_root_and_under_its_module() {
    let mut value = 7u64;
    let tagged: petr::TaggedNonNull<u64, 3> =
        TaggedNonNull::<u64, 3>::from_mut(&mut value, 5).unwrap();
    assert_eq!(tagged.tag(), 5);
    // compared, not followed
    assert_eq!(tagged.clean().as_ptr(), std::ptr::from_mut(&mut value));
    let _: Option<LowTagLayout<3>> = None::<petr::LowTagLayout<3>>;
}

/// One item of each module, so that a crate that falls out of the facade does not go unseen.
#[test]
fn every_module_is_there() {
    let window = petr::temporal::Window::new(4, 0b0101, 0).unwrap();
    assert!(window.eligible(petr::temporal::Tick(6)));
    let refused = petr::temporal::Window::new(0, 1, 0).unwrap_err();
    let _: Box<dyn std::error::Error> = Box::new(refused);

    assert_eq!(petr::spatial::Morton2(0), petr::spatial::Morton2(0));
    fn is_error<T: std::error::Error + Send + Sync + 'static>() {}
    is_error::<petr::collections::KeyedArenaError>();
    is_error::<petr::dispatch::DispatchError>();
    is_error::<petr::resource::ResourceError>();
    is_error::<petr::protection::ProtectionError>();
    is_error::<petr::affinity::AffinityError>();
    is_error::<petr::execution::ExecutionError>();
    is_error::<petr::core::TagError>();
}
