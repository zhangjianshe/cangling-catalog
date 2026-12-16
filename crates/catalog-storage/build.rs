// sqlx::migrate! 在编译期嵌入 migrations/；新增迁移文件时强制重新编译，避免新迁移未被嵌入而静默跳过。
fn main() {
    println!("cargo:rerun-if-changed=../../migrations");
}
