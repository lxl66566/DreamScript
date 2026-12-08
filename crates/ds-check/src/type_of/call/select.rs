//! Selection: the `as` vocabulary's static and member resolution — qualified
//! paths, inherent and trait method selection, the dispatch facts they record,
//! and the `.err`/`.ok` handler arms and extraction calls result types answer
//! through.

mod dispatch;
mod extraction;
mod handler;
mod member;
mod method;
mod refusal;
mod route;
mod str_call;
mod type_keyed;
mod width;
