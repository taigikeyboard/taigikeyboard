import SwiftUI

let gridTints: [Color] = [.teal, .blue, .purple, .pink, .orange]

func gridShortcuts(_ stored: String, bank: Int = 0) -> [String] {
    let values = stored.components(separatedBy: "\u{1f}")
    let count = bank == 4 ? 9 : 18
    if values.count == count {
        return values
    }
    var request = Taigi_Engine_GoodTaigiStroke()
    request.key = -1
    return Array((RustEngineBridge.goodTaigi(request)?.defaults ?? []).dropFirst(bank * 18).prefix(count))
}

struct GoodTaigiPreview: View {
    let mode: InputMode
    private var keys: [String] {
        switch mode {
        case .poj: ["p", "t", "k", "ch", "a", "i", "e", "o", "u"]
        case .tps: ["ㄅ", "ㄉ", "ㄍ", "ㄗ", "ㄚ", "ㆤ", "ㄜ", "ㄧ", "ㄨ"]
        default: ["p", "t", "k", "ts", "a", "e", "o", "i", "u"]
        }
    }

    var body: some View {
        GeometryReader { proxy in
            VStack(spacing: 2) {
                ForEach(0 ..< 3, id: \.self) { row in
                    HStack(spacing: 2) {
                        ForEach(0 ..< 3, id: \.self) { col in
                            Text(verbatim: keys[row * 3 + col])
                                .font(.system(size: min(16, proxy.size.height * 0.2)))
                                .foregroundStyle(.primary)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                                .background(Color(uiColor: .systemBackground), in: RoundedRectangle(cornerRadius: 4))
                        }
                    }
                }
            }.padding(3)
        }.aspectRatio(1.9, contentMode: .fit).background(Color(uiColor: .systemGray4))
    }
}
