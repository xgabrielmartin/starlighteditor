// Golden-frame test for the C++ core: runs shared/cases.txt and compares
// every dump with shared/golden/ byte for byte (format: SPEC.md, section 7).
//
//   ./test_golden <repo root>
#include "bgcore.hpp"

#include <cstdio>
#include <fstream>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>

namespace {

struct Case {
    std::string name, kind;
    int cols = 0, rows = 0, intensity = 0, speed = 0, sky = 0, transparent = 0, tab = 4;
    uint32_t seed = 0, base = 0;
    std::vector<int> snaps;
    std::vector<std::string> lines;
};

std::string read_file(const std::string& path) {
    std::ifstream f(path, std::ios::binary);
    std::ostringstream s;
    s << f.rdbuf();
    return s.str();
}

std::string hex(uint32_t v, int width, bool upper) {
    char b[16];
    std::snprintf(b, sizeof b, upper ? "%0*X" : "%0*x", width, v);
    return b;
}

// `T` for cells left to the text, else ch/fg/bg.
void dump_frame(std::string& out, const Case& c, const std::vector<bgcore::Cell>& cells, int frame) {
    out += "frame " + std::to_string(frame) + "\n";
    for (int y = 0; y < c.rows; y++) {
        bgcore::Span span = y < static_cast<int>(c.lines.size()) ? bgcore::line_span(c.lines[y], c.tab) : bgcore::Span{};
        for (int x = 0; x < c.cols; x++) {
            if (x > 0) out += ' ';
            const bgcore::Cell& cell = cells[y * c.cols + x];
            if (x >= span.from && x < span.to)
                out += 'T';
            else
                out += hex(cell.ch, 4, true) + "/" + hex(cell.fg, 6, false) + "/" + hex(cell.bg, 6, false);
        }
        out += '\n';
    }
}

std::string run_case(const std::string& root, const Case& c) {
    std::string out = "case " + c.name + "\n";
    std::vector<bgcore::Cell> cells;
    std::string data = read_file(root + "/shared/skies/starlight" + std::to_string(c.sky) + ".bin");
    bgcore::Stars stars(c.seed, std::vector<uint8_t>(data.begin(), data.end()), bgcore::sky_flags(c.sky));
    stars.resize(c.cols, c.rows);
    size_t snap = 0;
    for (int frame = 1; frame <= c.snaps.back(); frame++) {
        stars.advance(1.0 / 24.0, c.speed);
        if (frame == c.snaps[snap]) {
            stars.paint(c.base, c.intensity, c.transparent != 0, cells);
            dump_frame(out, c, cells, frame);
            snap++;
        }
    }
    return out;
}

std::string hash_vectors() {
    const unsigned long long V[][3] = {
        {0, 0, 0}, {1, 0, 0}, {7, 1, 1}, {7, 2, 1}, {42, 1000, 16}, {2147483647ull, 123456789ull, 903},
        {5, 0, 7}, {5, 1, 7}, {5, 2, 7}, {99, 1099511627775ull, 1073741823ull},
    };
    std::string out;
    for (const auto& v : V) {
        char b[160];
        std::snprintf(b, sizeof b, "hash01(%llu, %llu, %llu) = %.17g\n", v[0], v[1], v[2], bgcore::hash01(v[0], v[1], v[2]));
        out += b;
    }
    return out;
}

}  // namespace

int main(int argc, char** argv) {
    std::string root = argc > 1 ? argv[1] : "..";
    int passed = 0, failed = 0;
    auto check = [&](const std::string& name, const std::string& got) {
        bool ok = got == read_file(root + "/shared/golden/" + name + ".txt");
        std::cout << (ok ? "ok   " : "FAIL ") << name << "\n";
        (ok ? passed : failed)++;
    };
    check("hash01", hash_vectors());

    std::istringstream in(read_file(root + "/shared/cases.txt"));
    std::string line;
    Case c;
    bool in_lines = false;
    while (std::getline(in, line)) {
        if (in_lines) {
            if (line != "end") {
                c.lines.push_back(line);
                continue;
            }
            in_lines = false;
            check(c.name, run_case(root, c));
            c = Case{};
            continue;
        }
        if (line.empty() || line[0] == '#') continue;
        std::istringstream words(line);
        std::string key;
        words >> key;
        if (key == "case") words >> c.name;
        else if (key == "kind") words >> c.kind;
        else if (key == "size") words >> c.cols >> c.rows;
        else if (key == "seed") words >> c.seed;
        else if (key == "intensity") words >> c.intensity;
        else if (key == "speed") words >> c.speed;
        else if (key == "sky") words >> c.sky;
        else if (key == "transparent") words >> c.transparent;
        else if (key == "tab") words >> c.tab;
        else if (key == "base") words >> std::hex >> c.base;
        else if (key == "snap") {
            for (int f; words >> f;) c.snaps.push_back(f);
        } else if (key == "lines") in_lines = true;
        else {
            std::cerr << "cases.txt: cannot read \"" << line << "\"\n";
            return 2;
        }
    }
    std::cout << passed << " passed, " << failed << " failed\n";
    return failed ? 1 : 0;
}
