// Vérification de types seulement : les noms du contrat ne gênent pas un écran SwiftUI.
import MemoraCore
import SwiftUI

struct Screen: View {
    let memora: Memora
    let profile: String
    @State private var days: [PlanningDay] = []

    var body: some View {
        List(days, id: \.date) { Text($0.date) }
            .task {
                let now = Int64(Date.now.timeIntervalSince1970)
                let week = try? await memora.planning(
                    profile: profile, view: .week, date: "2026-10-01", nowUtc: now)
                days = week ?? []
            }
    }
}
