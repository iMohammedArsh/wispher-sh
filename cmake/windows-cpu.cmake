# Windows builds of the speech engine (whisper.cpp). By default ggml tunes itself to the computer
# that builds it, so a release could crash on another processor. Fix the baseline to AVX2 (Intel
# and AMD since about 2015); Hams checks for it before loading a model. Does nothing elsewhere.
if(WIN32)
  set(GGML_NATIVE OFF CACHE BOOL "" FORCE)
  foreach(feature SSE42 AVX AVX2 BMI2 FMA F16C)
    set(GGML_${feature} ON CACHE BOOL "" FORCE)
  endforeach()

  # The Rust `cmake` crate replaces the release flags on Visual Studio builds and leaves the
  # optimisation out, which made a sentence take over a minute to transcribe.
  if(MSVC)
    foreach(language C CXX)
      foreach(config RELEASE RELWITHDEBINFO)
        set(CMAKE_${language}_FLAGS_${config} "/nologo /MD /O2 /Ob2 /DNDEBUG /utf-8 /EHsc" CACHE STRING "" FORCE)
      endforeach()
    endforeach()
  endif()
endif()
