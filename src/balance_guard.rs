use crate::audit_mailer::{send_recharge_notice, RechargeAuditNotice};
use crate::infrai_client::{
    ConfigureAutorechargeRequest, InfraiClient, InfraiError, InfraiNamespace, TopupRequest,
};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PaymentEvent {
    pub service_name: String,
    pub charge_usd: f64,
    pub current_balance_usd: f64,
    pub trigger_balance_usd: f64,
    pub recharge_amount_usd: f64,
    pub finance_email: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RiskAction {
    Observe,
    ConfigureOnly,
    RechargeNow,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RechargeDecision {
    pub action: RiskAction,
    pub projected_balance_usd: f64,
    pub reason: &'static str,
}

#[derive(Debug)]
pub enum BalanceGuardError {
    Infrai(InfraiError),
}

impl std::fmt::Display for BalanceGuardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Infrai(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for BalanceGuardError {}

impl From<InfraiError> for BalanceGuardError {
    fn from(value: InfraiError) -> Self {
        Self::Infrai(value)
    }
}

pub fn decide_recharge(event: &PaymentEvent) -> RechargeDecision {
    let projected_balance = (event.current_balance_usd - event.charge_usd).max(0.0);

    if projected_balance <= event.trigger_balance_usd * 0.5 {
        return RechargeDecision {
            action: RiskAction::RechargeNow,
            projected_balance_usd: projected_balance,
            reason: "projected balance falls below half the trigger",
        };
    }

    if projected_balance <= event.trigger_balance_usd {
        return RechargeDecision {
            action: RiskAction::ConfigureOnly,
            projected_balance_usd: projected_balance,
            reason: "projected balance enters the trigger band",
        };
    }

    RechargeDecision {
        action: RiskAction::Observe,
        projected_balance_usd: projected_balance,
        reason: "balance remains above the trigger",
    }
}

#[derive(Debug)]
pub struct WorkflowOutcome {
    pub decision: RechargeDecision,
    pub balance_snapshot_usd: f64,
    pub notification_message_id: Option<String>,
}

pub async fn handle_payment_event(
    infrai: &InfraiClient,
    event: PaymentEvent,
) -> Result<WorkflowOutcome, BalanceGuardError> {
    let names = InfraiNamespace::new();
    let _ = names.account.autorecharge().configure();
    let _ = names.account.balance();
    let _ = names.account.topup();
    let _ = names.email.send();

    let balance_snapshot = infrai.account_balance().await?;
    let decision = decide_recharge(&event);

    infrai
        .account_autorecharge_configure(&ConfigureAutorechargeRequest {
            trigger_balance: event.trigger_balance_usd,
            recharge_amount: event.recharge_amount_usd,
        })
        .await?;

    let mut notification_message_id = None;

    if decision.action == RiskAction::RechargeNow {
        let idempotency_key = format!("{}-{}", event.service_name, Uuid::new_v4());

        infrai
            .account_topup(&TopupRequest {
                amount: event.recharge_amount_usd,
                idempotency_key: idempotency_key.clone(),
            })
            .await?;

        let message_id = send_recharge_notice(
            infrai,
            &RechargeAuditNotice {
                finance_to: event.finance_email.clone(),
                service_name: event.service_name.clone(),
                previous_balance_usd: balance_snapshot.balance,
                recharge_amount_usd: event.recharge_amount_usd,
                trigger_balance_usd: event.trigger_balance_usd,
                idempotency_key,
            },
        )
        .await?;

        notification_message_id = Some(message_id);
    }

    Ok(WorkflowOutcome {
        decision,
        balance_snapshot_usd: balance_snapshot.balance,
        notification_message_id,
    })
}

#[cfg(test)]
mod tests {
    use super::{decide_recharge, PaymentEvent, RechargeDecision, RiskAction};

    #[test]
    fn recharges_when_projected_balance_is_below_half_trigger() {
        let event = PaymentEvent {
            service_name: "ledger-api".to_string(),
            charge_usd: 18.0,
            current_balance_usd: 25.0,
            trigger_balance_usd: 20.0,
            recharge_amount_usd: 100.0,
            finance_email: "finance@example.com".to_string(),
        };

        let decision = decide_recharge(&event);

        assert_eq!(
            decision,
            RechargeDecision {
                action: RiskAction::RechargeNow,
                projected_balance_usd: 7.0,
                reason: "projected balance falls below half the trigger",
            }
        );
    }
}
