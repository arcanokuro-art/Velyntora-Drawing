#pragma once
#include <vector>
#include <cstdint>
namespace velyntora {class Canvas{public:int width_,height_;std::vector<std::uint32_t> pixels_,strokeBase_;std::vector<float> strokeCoverage_;Canvas(int w,int h):width_(w),height_(h),pixels_(w*h){}const std::vector<std::uint32_t>& pixels()const{return pixels_;}void beginOpacityStroke(){strokeBase_=pixels_;strokeCoverage_.assign(pixels_.size(),0);}};}
