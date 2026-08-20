#include "rlbabel_thai.h"
#include <iostream>

int main() {
    auto& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    dll.CallDLL(dllInitialise, 0, 0, 0, 0);
    dll.CallDLL(dllTextoutStart, reinterpret_cast<intptr_t>("ข้อความทดสอบ"), 0, 0, 0);

    // In RealLive scripts, __addr(__rlb_buffer) in strS[0] is 0x00120000.
    // In RealLive scripts, __addr(__rlb_temp0) in intA[0] is 0x00000000.
    intptr_t packed_strS_0 = (RealLiveMemory::STRS_LOCATION << 16) | 0; // 0x00120000
    intptr_t packed_intA_0 = (0 << 16) | 0;                            // 0x00000000

    std::cout << "[REPRO] Invoking CallDLL(12, 0x00120000, 0x00000000)..." << std::endl;
    std::cout.flush();

    // This will crash if CallDLL treats 0x00120000 as a raw pointer due to > 0x100000 check
    int code = dll.CallDLL(dllTextoutGetChar, packed_strS_0, packed_intA_0, 0, 0);

    std::cout << "[REPRO] Returned status code: " << code << std::endl;
    char* str_val = dll.GetSvar(packed_strS_0);
    int32_t* int_val = dll.GetIvar(packed_intA_0);
    std::cout << "[REPRO] strS[0] content: [" << (str_val ? str_val : "NULL") << "]" << std::endl;
    std::cout << "[REPRO] intA[0] content: " << (int_val ? *int_val : -999) << std::endl;

    return 0;
}
