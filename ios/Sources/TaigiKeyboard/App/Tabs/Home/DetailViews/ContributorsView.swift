import SwiftUI

/// Contributors page: GitHub avatars only (bundled by `make contributors`);
/// each opens that contributor's GitHub profile.
struct ContributorsView: View {
    @Environment(DisplayLanguageStore.self) private var lang

    private static let avatarSize: CGFloat = 64
    private let columns = [GridItem(.adaptive(minimum: Self.avatarSize), spacing: 20)]

    var body: some View {
        ScrollView {
            LazyVGrid(columns: columns, spacing: 20) {
                ForEach(Contributors.all, id: \.login) { contributor in
                    Link(destination: URL(string: "https://github.com/\(contributor.login)")!) {
                        Image(contributor.image)
                            .resizable()
                            .scaledToFill()
                            .frame(width: Self.avatarSize, height: Self.avatarSize)
                            .clipShape(Circle())
                    }
                    .accessibilityLabel(contributor.login)
                }
            }
            .padding()
        }
        // Matches the Form-backed sibling pages; a bare ScrollView defaults to systemBackground.
        .background(Color(.systemGroupedBackground))
        .navigationTitle(lang.string(.homeContributors))
        .navigationBarTitleDisplayMode(.large)
    }
}
