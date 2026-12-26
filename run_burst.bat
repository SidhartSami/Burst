@echo off
cd /d "%~dp0"
cargo build --locked --release --bins || exit /b 1
target\release\burst-desktop.exe %*
