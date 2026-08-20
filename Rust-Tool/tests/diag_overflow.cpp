#include "../Dsound-dll/rlbabel_thai.h"
#include <iostream>

int main() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetWindowMetrics(300, 200, 24, 32);

    std::string super_long = "กรุงเทพมหานครอมรรัตนโกสินทร์มหินทรายุธยามหาดิลกภพนพรัตนราชธานีบูรีรมย์";
    engine.AddDictionaryWord(super_long);

    engine.TextoutStart(super_long.c_str());

    char buf[256];
    int xmod = 0;
    int count = 0;
    while (true) {
        buf[0] = '\0';
        int code = engine.TextoutGetChar(buf, &xmod);
        if (code == getcEndOfString) break;
        std::cout << "Step " << count++ << ": code=" << code << ", xmod=" << xmod << ", chunk=" << buf << "\n";
    }

    std::cout << "Final xmod: " << xmod << " (window_width: " << engine.Metrics().window_width << ")\n";
    return 0;
}
