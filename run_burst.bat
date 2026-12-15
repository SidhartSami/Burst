@echo off
cd /d "%~dp0"
if not exist frontend\node_modules call npm.cmd ci --prefix frontend || exit /b 1
call npm.cmd run build --prefix frontend || exit /b 1
cargo build --locked --release --bins || exit /b 1
target\release\burst-desktop.exe %*
