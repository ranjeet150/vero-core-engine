#![cfg(test)]

use soroban_sdk::{
    testutils::{Address as _, Ledger},
    vec, Address, BytesN, Env,
};
use engine_core::core::control_plane::{ControlPlane, ControlPlaneClient};
use engine_core::types::{Proposal, ProposalState};

fn setup_control_plane<'a>(env: &'a Env) -> (ControlPlaneClient<'a>, Address) {
    env.mock_all_auths();
    let contract_id = env.register_contract(None, ControlPlane);
    let client = ControlPlaneClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin);
    (client, admin)
}

#[test]
fn test_control_plane_treasury_outflow_and_snapshot_flow() {
    let env = Env::default();
    let (client, admin) = setup_control_plane(&env);

    client.init_treasury(&admin, &admin);

    let unlock_at = client.schedule_outflow(&admin, &1u64, &500i128);
    let outflow = client.get_outflow(&1u64).unwrap();
    assert_eq!(outflow.amount, 500);
    assert!(!outflow.executed);

    // Advance ledger past the 24-hour timelock.
    env.ledger().with_mut(|l| l.timestamp = unlock_at + 1);
    let executed = client.execute_outflow(&admin, &1u64);
    assert!(executed.executed);

    let context = soroban_sdk::Map::new(&env);
    let snap_id = client.record_snapshot(
        &admin,
        &1_000i128,
        &5u32,
        &engine_core::types::TriggerKind::Manual,
        &context,
    );
    assert_eq!(snap_id, 1);
    let latest = client.get_latest_snapshot().unwrap();
    assert_eq!(latest.total_balance, 1_000);
    assert_eq!(latest.account_count, 5);
}

#[test]
#[should_panic]
fn test_control_plane_treasury_unauthorized_rejected() {
    let env = Env::default();
    let (client, admin) = setup_control_plane(&env);
    let attacker = Address::generate(&env);

    client.init_treasury(&admin, &admin);
    client.schedule_outflow(&attacker, &1u64, &100i128);
}

#[test]
fn test_control_plane_burn_to_valid_address() {
    let env = Env::default();
    let (client, admin) = setup_control_plane(&env);
    let recipient = Address::generate(&env);

    client.burn_to(&admin, &recipient, &42i128);
}

#[test]
#[should_panic]
fn test_control_plane_burn_to_zero_amount_panics() {
    let env = Env::default();
    let (client, admin) = setup_control_plane(&env);
    let recipient = Address::generate(&env);

    client.burn_to(&admin, &recipient, &0i128);
}

#[test]
fn test_control_plane_emergency_recovery_flow() {
    let env = Env::default();
    let (client, admin) = setup_control_plane(&env);
    let admin2 = Address::generate(&env);
    let token = Address::generate(&env);
    let dest = Address::generate(&env);

    client.init_recovery(&admin, &vec![&env, admin.clone(), admin2.clone()], &2u32);
    client.request_recovery(&admin, &token, &dest, &100i128);

    let approvals = client.pending_recovery_approvals();
    assert_eq!(approvals.len(), 1);
    assert_eq!(approvals.get(0).unwrap(), admin);
}

#[test]
#[should_panic]
fn test_control_plane_governed_upgrade_requires_approved_proposal() {
    let env = Env::default();
    let (client, admin) = setup_control_plane(&env);
    let wasm_hash = BytesN::from_array(&env, &[7u8; 32]);

    let proposal = Proposal {
        id: 0,
        action_hash: wasm_hash.clone(),
        proposer: admin.clone(),
        approved_by: vec![&env],
        state: ProposalState::Pending,
    };
    let proposal_id = client.propose(&proposal);

    // Must panic because proposal is not yet approved.
    client.governed_upgrade(&admin, &proposal_id, &wasm_hash);
}
