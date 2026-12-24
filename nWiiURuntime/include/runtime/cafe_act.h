#pragma once

#include "runtime/executor.h"

#include <cstddef>
#include <cstdint>
#include <span>

namespace nwii::runtime {
class CafeRuntime;

// Host-observable nn::act (Nintendo account) state. This runtime models a
// single default local (non-network) account exactly as Decaf's IOS fpd act
// server materialises one when no saved account data exists
// (ios_fpd_act_accountdata.cpp createAccount / initialiseAccounts): the first
// free slot is slot 1, and the account carries source-accurate persistent id,
// principal id, and parental-control slot values. No NNID, network account,
// online credential, or server session is modeled or fabricated.
struct ActState {
    // nn::act::Initialize / Finalize reference count. Decaf's nn_act_client
    // increments on Initialize and decrements on Finalize; Finalize on a zero
    // count returns nn::act::ResultNotInitialised.
    uint32_t init_ref_count{};

    bool operator==(const ActState&) const = default;
};

// Decaf ios_fpd_act default-local-account values (no /vol save data present):
//   getSlotNoForAccount(accounts[0]) == index 0 + 1 == 1
inline constexpr uint8_t kActDefaultSlot = 1;
//   generatePersistentId() == ++persistentIdManager.persistentIdHead, and
//   loadPersistentIdManager() defaults the head to 0x80000000 with no file.
inline constexpr uint32_t kActDefaultPersistentId = 0x80000001;
//   createAccount(): account->principalId = 1
inline constexpr uint32_t kActDefaultPrincipalId = 1;
//   createAccount(): account->parentalControlSlotNo = 1
inline constexpr uint8_t kActDefaultParentalControlSlot = 1;

// nn::act slot selectors (nn_act_types.h).
inline constexpr uint8_t kActCurrentUserSlot = 254;
// Asks for the console's own value instead of an account's.
inline constexpr uint8_t kActSystemSlot = 255;
inline constexpr uint32_t kActSystemTransferableId = 0x80000000;

// nn::Result values (decaf nn/nn_result.h layout: (level << 29) |
// (module << 20) | description; NN_ACT module == 7, LEVEL_USAGE == -2 (0b110),
// LEVEL_STATUS == -3 (0b101)). Success is any value >= 0; nn::ResultSuccess is 0.
inline constexpr uint32_t kNnResultSuccess = 0;
//   nn::act::ResultInvalidPointer { NN_ACT, LEVEL_USAGE, 0x12C80 }
inline constexpr uint32_t kActResultInvalidPointer = 0xC0712C80;
//   nn::act::ResultAccountNotFound { NN_ACT, LEVEL_STATUS, 0x1F480 }
inline constexpr uint32_t kActResultAccountNotFound = 0xA071F480;
//   nn::act::ResultNotInitialised { NN_ACT, LEVEL_USAGE, 0xFA80 }
inline constexpr uint32_t kActResultNotInitialised = 0xC070FA80;

// The console has one account, so only its slot and the current-user alias
// name it.
inline constexpr bool act_slot_occupied(uint8_t slot) {
    return slot == kActDefaultSlot || slot == kActCurrentUserSlot;
}

class CafeAct {
public:
    // Fills in the 96-byte FFLStoreData, or returns false.
    static constexpr size_t kMiiSize = 96;
    using MiiSource = bool (*)(std::span<uint8_t, kMiiSize>);

    CafeAct() = default;
    CafeAct(const CafeAct&) = delete;
    CafeAct& operator=(const CafeAct&) = delete;
    CafeAct(CafeAct&&) = delete;
    CafeAct& operator=(CafeAct&&) = delete;

    void register_handlers(CafeRuntime& runtime);
    // Where the account's Mii comes from; an account without one reports that
    // it has none.
    void set_mii_source(MiiSource source) { mii_source_ = source; }
    const ActState& state() const { return state_; }

private:
    HleAction get_mii(CPUContext& cpu, GuestMemory& memory, uint8_t slot);

    ActState state_;
    MiiSource mii_source_{};
};
} // namespace nwii::runtime
