#include "../Dsound-dll/rlbabel_thai.h"
#include <iostream>
#include <iomanip>

int main() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);

    for (int i = 0; i <= 42; ++i) {
        engine.TextoutStart("ทดสอบ ");
        engine.TextoutAppend("รอบที่ ");
        std::string num = std::to_string(i);
        engine.TextoutAppend(num.c_str());

        std::string text_out;
        char buf[256];
        int xmod = 0;
        std::vector<int> codes;
        while (true) {
            buf[0] = '\0';
            int code = engine.TextoutGetChar(buf, &xmod);
            codes.push_back(code);
            if (code == getcEndOfString) break;
            if (code == getcPrintChar) text_out += buf;
        }

        std::string expected = "ทดสอบ รอบที่ " + num;
        if (text_out != expected || i >= 39) {
            std::cout << "Iteration " << i << ":\n";
            std::cout << "  Expected: [" << expected << "]\n";
            std::cout << "  Actual:   [" << text_out << "]\n";
            std::cout << "  Codes: ";
            for (int c : codes) std::cout << c << " ";
            std::cout << "\n";
            std::cout << "  Cursor: x=" << engine.Metrics().insertion_x << ", y=" << engine.Metrics().insertion_y << "\n";
        }
    }
    return 0;
}
