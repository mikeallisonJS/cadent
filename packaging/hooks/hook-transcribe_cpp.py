"""No upstream hook exists. The binding finds its native half through the
`transcribe_cpp.native` entry point and opens it with ctypes, and that library
then opens every ggml backend beside it, so nothing here is visible to import
analysis. Without the metadata the entry point is gone and `import
transcribe_cpp` raises; without contract.json the provider does.

The metadata also carries the licence texts of transcribe.cpp, ggml and miniz,
which ask to travel with the binaries."""

from PyInstaller.utils.hooks import (
    collect_data_files,
    collect_dynamic_libs,
    copy_metadata,
)

hiddenimports = ["transcribe_cpp_native"]
binaries = collect_dynamic_libs("transcribe_cpp_native")
datas = (collect_data_files("transcribe_cpp_native")
         + copy_metadata("transcribe-cpp")
         + copy_metadata("transcribe-cpp-native"))
