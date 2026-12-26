#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UserId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Admin,
    Client,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actor {
    pub id: UserId,
    pub role: Role,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Administer,
    CreateClient,
    ViewClient {
        owner: UserId,
    },
    UpdateClient {
        owner: UserId,
    },
    DeleteClient {
        owner: UserId,
    },
    /// An administrator's restriction is worthless if the owner can lift it.
    ChangeClientLimits,
    /// Server routes redirect traffic of the whole host, not of one client.
    ChangeServerRoutes,
    EditProfile {
        user: UserId,
    },
}

impl Actor {
    pub fn may(self, action: Action) -> bool {
        match action {
            Action::EditProfile { user } => user == self.id,
            Action::Administer
            | Action::CreateClient
            | Action::ChangeClientLimits
            | Action::ChangeServerRoutes => self.is_admin(),
            Action::ViewClient { owner }
            | Action::UpdateClient { owner }
            | Action::DeleteClient { owner } => self.is_admin() || owner == self.id,
        }
    }

    fn is_admin(self) -> bool {
        self.role == Role::Admin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: UserId = UserId(1);
    const SOMEONE_ELSE: UserId = UserId(2);

    fn allowed(role: Role) -> Vec<Action> {
        let actor = Actor { id: ME, role };
        every_action()
            .into_iter()
            .filter(|action| actor.may(*action))
            .collect()
    }

    fn every_action() -> Vec<Action> {
        let mut actions = vec![
            Action::Administer,
            Action::CreateClient,
            Action::ChangeClientLimits,
            Action::ChangeServerRoutes,
        ];
        for id in [ME, SOMEONE_ELSE] {
            actions.extend([
                Action::ViewClient { owner: id },
                Action::UpdateClient { owner: id },
                Action::DeleteClient { owner: id },
                Action::EditProfile { user: id },
            ]);
        }
        actions
    }

    #[test]
    fn admins_may_do_everything_except_edit_another_profile() {
        let mut expected = every_action();
        expected.retain(|action| *action != Action::EditProfile { user: SOMEONE_ELSE });
        assert_eq!(allowed(Role::Admin), expected);
    }

    #[test]
    fn client_users_only_reach_what_they_own() {
        assert_eq!(
            allowed(Role::Client),
            [
                Action::ViewClient { owner: ME },
                Action::UpdateClient { owner: ME },
                Action::DeleteClient { owner: ME },
                Action::EditProfile { user: ME },
            ]
        );
    }
}
