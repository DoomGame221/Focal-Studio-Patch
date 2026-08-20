#include "rlbabel_thai.h"
#include <iostream>
#include <cassert>

// Clean resolver simulation
static char* FixedGetSvar(intptr_t addr, RlBabelThaiDLL& dll) {
    return dll.GetSvar(addr);
}

static int32_t* FixedGetIvar(intptr_t addr, RlBabelThaiDLL& dll) {
    return dll.GetIvar(addr);
}

int main() {
    auto& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    std::cout << "[VERIFY] Testing GetSvar and GetIvar directly with RealLive packed addresses:" << std::endl;
    intptr_t packed_strS_0 = (RealLiveMemory::STRS_LOCATION << 16) | 0; // 0x00120000
    intptr_t packed_intA_0 = (0 << 16) | 0;                            // 0x00000000
    intptr_t packed_intZ_0 = (25 << 16) | 0;                           // 0x00190000

    char* s = FixedGetSvar(packed_strS_0, dll);
    int32_t* iA = FixedGetIvar(packed_intA_0, dll);
    int32_t* iZ = FixedGetIvar(packed_intZ_0, dll);

    assert(s != nullptr);
    assert(iA != nullptr);
    assert(iZ != nullptr);

    std::cout << "[VERIFY] Successfully resolved pointers without crash!" << std::endl;

    // Simulate TextoutGetChar writing to resolved pointers
    dll.Engine().Initialize(0, 0);
    dll.Engine().TextoutStart("ทดสอบข้อความ");
    int code = dll.Engine().TextoutGetChar(s, iA);

    std::cout << "[VERIFY] TextoutGetChar code: " << code << ", output: [" << s << "], xmod: " << *iA << std::endl;
    assert(code == getcPrintChar);
    assert(std::string(s).length() > 0);
    assert(*iA > 0);

    std::cout << "[VERIFY] Clean resolution verification PASSED!" << std::endl;
    return 0;
}
