//! Hands a query on as the view that it is, if it has the type of one.
#![allow(dead_code)]

use std::{
  any::TypeId,
  marker::PhantomData,
  mem::{self, ManuallyDrop},
};

use keyway::{Comparable, Stored};

/// The type without its lifetimes, as the crate `typeid` finds it.
fn type_of<T>() -> TypeId {
  trait Any {
    fn id(&self) -> TypeId
    where
      Self: 'static;
  }

  impl<T> Any for PhantomData<T> {
    fn id(&self) -> TypeId
    where
      Self: 'static,
    {
      TypeId::of::<T>()
    }
  }

  let of = PhantomData::<T>;
  let of: &dyn Any = &of;
  // SAFETY: `id` reads nothing. It says which type that is, and that does not depend on a lifetime.
  Any::id(unsafe { mem::transmute::<&dyn Any, &(dyn Any + 'static)>(of) })
}

/// As it was asked for: `f` takes the view with every lifetime.
pub fn with_view<K: Stored + ?Sized, Q, R>(
  query: Q,
  f: impl for<'v> FnOnce(K::View<'v>) -> R,
) -> Result<R, Q> {
  if type_of::<Q>() != type_of::<K::View<'static>>() {
    return Err(query);
  }
  let query = ManuallyDrop::new(query);
  // The same type but for its lifetimes.
  let view = unsafe { mem::transmute_copy::<ManuallyDrop<Q>, K::View<'static>>(&query) };
  Ok(f(view))
}

/// Only if the query is exactly the view. The two bounds say so: an implementation of `Comparable` for
/// the same type with other lifetimes would overlap with the one that everything with `Ord` has.
pub fn exact<'k, K, Q, R>(query: Q, f: impl FnOnce(K::View<'k>) -> R) -> Result<R, Q>
where
  K: Stored + ?Sized,
  K::View<'k>: Comparable<Q> + Ord,
{
  if type_of::<Q>() != type_of::<K::View<'k>>() {
    return Err(query);
  }
  let query = ManuallyDrop::new(query);
  let view = unsafe { mem::transmute_copy::<ManuallyDrop<Q>, K::View<'k>>(&query) };
  Ok(f(view))
}
