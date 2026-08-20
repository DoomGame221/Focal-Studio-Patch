#include "rlbabel_thai.h"
#include <iostream>
#include <iomanip>

int main() {
    auto& dll = RlBabelThaiDLL::GetInstance();
    dll.SetHostInterface(nullptr, nullptr);
    dll.ResetSimulatedMemory();

    std::cout << "Testing CallDLL(12) with RealLive packed addresses:" << std::endl;
    intptr_t strS_0 = (RealLiveMemory::STRS_LOCATION << 16) | 0; // 0x00120000
    intptr_t intA_0 = (0 << 16) | 0;                            // 0x00000000
    intptr_t intZ_0 = (25 << 16) | 0;                           // 0x00190000

    std::cout << "strS_0 hex: 0x" << std::hex << strS_0 << std::dec << " (" << strS_0 << ")" << std::endl;
    std::cout << "intA_0 hex: 0x" << std::hex << intA_0 << std::dec << " (" << intA_0 << ")" << std::endl;
    std::cout << "intZ_0 hex: 0x" << std::hex << intZ_0 << std::dec << " (" << intZ_0 << ")" << std::endl;
    std::cout << "0x100000 in dec: " << 0x100000 << std::endl;

    std::cout << "Is strS_0 > 0x100000? " << (strS_0 > 0x100000 ? "YES (BUG: treated as raw pointer!)" : "NO") << std::endl;
    std::cout << "Is intZ_0 > 0x100000? " << (intZ_0 > 0x100000 ? "YES (BUG: treated as raw pointer!)" : "NO") << std::endl;

    return 0;
}
