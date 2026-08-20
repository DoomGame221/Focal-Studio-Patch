#include "../Dsound-dll/rlbabel_thai.h"
#include <iostream>

int main() {
    ThaiTextoutEngine engine;
    engine.Initialize(0, 0);
    engine.SetNameMod(0); // inline name mode

    // Start dialogue
    engine.TextoutStart("ข้อความ 1 ข้อความ 2 ข้อความ 3");

    // Fetch first 2 chars
    char buf[256];
    int xmod = 0;
    engine.TextoutGetChar(buf, &xmod);
    engine.TextoutGetChar(buf, &xmod);

    // Call StartNewScreen with raw speaker name "นางิสะ"
    engine.StartNewScreen("นางิสะ");

    std::cout << "WindowName after StartNewScreen: [" << engine.GetWindowName() << "]\n";

    std::string text_out;
    while (true) {
        buf[0] = '\0';
        int code = engine.TextoutGetChar(buf, &xmod);
        if (code == getcEndOfString) break;
        if (code == getcPrintChar) text_out += buf;
    }

    std::cout << "Text after StartNewScreen: [" << text_out << "]\n";
    return 0;
}
