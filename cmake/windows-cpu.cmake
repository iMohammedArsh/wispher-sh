# Windows builds of the speech engine (whisper.cpp). By default ggml tunes itself to the computer
# that builds it, so a release could crash on another processor. Fix the baseline to AVX2 (Intel
# and AMD since about 2015); Hams checks for it before loading a model. Does nothing elsewhere.
if(WIN32)
  set(GGML_NATIVE OFF CACHE BOOL "" FORCE)
  foreach(feature SSE42 AVX AVX2 BMI2 FMA F16C)
    set(GGML_${feature} ON CACHE BOOL "" FORCE)
  endforeach()
endif()
