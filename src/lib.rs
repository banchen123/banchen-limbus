// banchen123 の Limbus Company 汉化工具 —— 库目标
//
// 拆出 lib 的目的是让集成测试能够直接调用真实实现，
// 而不是在测试里重写一份「同构」代码（那样测不出真正的问题）。

pub mod app;
pub mod download;
pub mod extract;
pub mod locate;
pub mod platform;
pub mod theme;
pub mod ui;
pub mod version;
