// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

library SwigStorage {
    /// @custom:storage-location erc7201:swig.wallet.v1
    struct SwigStorageLayout {
        Counters counters;
        SwigsTable swigs;
        RolesTable roles;
        RoleActionsTable roleActions;
    }

    struct Counters {
        uint256 nextSwigId;
    }

    struct SwigsRow {
        bool exists;
        address createdBy;
        uint64 createdAt;
        uint32 nextRoleId;
    }

    struct SwigsTable {
        mapping(uint256 => SwigsRow) rows;
    }

    struct RolesRow {
        bool exists;
        address authority;
        bool labelIsSet;
        string label;
        uint64 createdAt;
    }

    struct RolesTable {
        mapping(uint256 => mapping(uint32 => RolesRow)) rows;
    }

    struct RoleActionsRow {
        bool exists;
        uint16 actionType;
        bytes payload;
    }

    struct RoleActionsTable {
        mapping(uint256 => mapping(uint32 => mapping(uint32 => RoleActionsRow))) rows;
    }

    bytes32 internal constant SWIG_STORAGE_LOCATION = 0xd79c2b5564d4e4f188113bc863fb8ce8075ec3f2040c5496bd786a886ca84200;

    function layout() internal pure returns (SwigStorageLayout storage $) {
        bytes32 slot = SWIG_STORAGE_LOCATION;
        assembly {
            $.slot := slot
        }
    }

    function counters() internal view returns (Counters storage row) {
        row = layout().counters;
    }

    function swigRef(uint256 swigId) internal view returns (SwigsRow storage row) {
        row = layout().swigs.rows[swigId];
    }

    function roleRef(uint256 swigId, uint32 roleId) internal view returns (RolesRow storage row) {
        row = layout().roles.rows[swigId][roleId];
    }

    function roleActionRef(uint256 swigId, uint32 roleId, uint32 actionId) internal view returns (RoleActionsRow storage row) {
        row = layout().roleActions.rows[swigId][roleId][actionId];
    }
}
