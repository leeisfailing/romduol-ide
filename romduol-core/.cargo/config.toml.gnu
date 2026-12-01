[build]
target = "x86_64-pc-windows-gnu"

[target.x86_64-pc-windows-gnu]
linker = "C:/msys64/mingw64/bin/x86_64-w64-mingw32-gcc.exe"
ar = "C:/msys64/mingw64/bin/x86_64-w64-mingw32-gcc-ar.exe"

[target.x86_64-pc-windows-gnu.build]
linker = "C:/msys64/mingw64/bin/x86_64-w64-mingw32-gcc.exe"
ar = "C:/msys64/mingw64/bin/x86_64-w64-mingw32-gcc-ar.exe"

[env]
CC = "C:/msys64/mingw64/bin/x86_64-w64-mingw32-gcc.exe"
AR = "C:/msys64/mingw64/bin/x86_64-w64-mingw32-gcc-ar.exe"
CARGO_BUILD_TARGET = "x86_64-pc-windows-gnu"
TMP = "C:/Users/kiml8/AppData/Local/Temp"
TEMP = "C:/Users/kiml8/AppData/Local/Temp"
RUSTFLAGS = "-C linker=C:/msys64/mingw64/bin/x86_64-w64-mingw32-gcc.exe"
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "C:/msys64/mingw64/bin/x86_64-w64-mingw32-gcc.exe"
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER = "C:/msys64/mingw64/bin/x86_64-w64-mingw32-gcc.exe"
HOST = "x86_64-pc-windows-gnu"
BUILD = "x86_64-pc-windows-gnu"