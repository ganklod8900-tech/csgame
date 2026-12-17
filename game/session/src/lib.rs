//! Independent client transport. The owning thread polls at simulation rate,
//! so network IO and authority updates do not depend on the GPU frame rate.
pub mod connection;
