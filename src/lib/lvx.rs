use thiserror::Error;

const PWM_PERIOD_SHIFT: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LvxRegister {
    period: u16,
    duty: u16,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LvxError {
    #[error("gpu powered down: LVX register is 0xFFFFFFFF")]
    PoweredDown,
    #[error("pwm period is zero")]
    ZeroPeriod,
    #[error("duty {duty} exceeds period {period}")]
    DutyAbovePeriod { period: u16, duty: u16 },
    #[error("brightness percent {0} is outside 0..=100")]
    PercentOutOfRange(u8),
}

impl LvxRegister {
    pub const fn from_raw(raw: u32) -> Result<Self, LvxError> {
        if raw == u32::MAX {
            return Err(LvxError::PoweredDown);
        }

        let [period_hi, period_lo, duty_hi, duty_lo] = raw.to_be_bytes();
        let period = u16::from_be_bytes([period_hi, period_lo]);
        let duty = u16::from_be_bytes([duty_hi, duty_lo]);

        if period == 0 {
            return Err(LvxError::ZeroPeriod);
        }
        if duty > period {
            return Err(LvxError::DutyAbovePeriod { period, duty });
        }

        Ok(Self { period, duty })
    }

    pub fn from_percent(period: u16, percent: u8) -> Result<Self, LvxError> {
        if period == 0 {
            return Err(LvxError::ZeroPeriod);
        }
        if percent > 100 {
            return Err(LvxError::PercentOutOfRange(percent));
        }

        let percent = u16::from(percent);
        // Split multiplication keeps the product within u16.
        let scaled = period / 100 * percent + period % 100 * percent / 100;
        let duty = if scaled == 0 { 1 } else { scaled };

        Ok(Self { period, duty })
    }

    pub const fn period(self) -> u16 {
        self.period
    }

    pub const fn duty(self) -> u16 {
        self.duty
    }

    pub fn percent(self) -> u8 {
        let percent = u32::from(self.duty) * 100 / u32::from(self.period);
        u8::try_from(percent).unwrap_or(100)
    }

    pub fn raw(self) -> u32 {
        u32::from(self.period) << PWM_PERIOD_SHIFT | u32::from(self.duty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_period_and_duty_from_raw_register() {
        let register = LvxRegister::from_raw(0x03E8_01F4).unwrap();

        assert_eq!(register.period(), 1000);
        assert_eq!(register.duty(), 500);
        assert_eq!(register.percent(), 50);
    }

    #[test]
    fn accepts_zero_duty_register_write_value() {
        let register = LvxRegister::from_raw(0x03E8_0000).unwrap();

        assert_eq!(register.duty(), 0);
        assert_eq!(register.percent(), 0);
    }

    #[test]
    fn rejects_powered_down_register() {
        assert_eq!(LvxRegister::from_raw(u32::MAX), Err(LvxError::PoweredDown));
    }

    #[test]
    fn rejects_zero_period() {
        assert_eq!(LvxRegister::from_raw(5), Err(LvxError::ZeroPeriod));
        assert_eq!(LvxRegister::from_percent(0, 50), Err(LvxError::ZeroPeriod));
    }

    #[test]
    fn rejects_duty_above_period() {
        assert_eq!(
            LvxRegister::from_raw(0x0064_0065),
            Err(LvxError::DutyAbovePeriod {
                period: 100,
                duty: 101,
            })
        );
    }

    #[test]
    fn truncates_percent_with_integer_division() {
        let nearly_full = LvxRegister::from_raw(0x03E8_03E7).unwrap();
        let low = LvxRegister::from_raw(0x03E8_0001).unwrap();

        assert_eq!(nearly_full.percent(), 99);
        assert_eq!(low.percent(), 0);
    }

    #[test]
    fn trims_duty_with_integer_division() {
        let fifty = LvxRegister::from_percent(3, 50).unwrap();
        let ninety_nine = LvxRegister::from_percent(3, 99).unwrap();

        assert_eq!(fifty.duty(), 1);
        assert_eq!(ninety_nine.duty(), 2);
    }

    #[test]
    fn clamps_zero_percent_to_minimum_duty() {
        let register = LvxRegister::from_percent(1000, 0).unwrap();
        let single_step = LvxRegister::from_percent(1, 0).unwrap();

        assert_eq!(register.duty(), 1);
        assert_eq!(register.percent(), 0);
        assert_eq!(single_step.duty(), 1);
        assert_eq!(single_step.percent(), 100);
    }

    #[test]
    fn maps_full_percent_to_period() {
        let register = LvxRegister::from_percent(1000, 100).unwrap();

        assert_eq!(register.duty(), 1000);
        assert_eq!(register.percent(), 100);
    }

    #[test]
    fn rejects_percent_above_100() {
        assert_eq!(
            LvxRegister::from_percent(1000, 101),
            Err(LvxError::PercentOutOfRange(101))
        );
    }

    #[test]
    fn round_trips_register_between_percent_and_raw() {
        let register = LvxRegister::from_percent(1000, 50).unwrap();

        assert_eq!(register.raw(), 0x03E8_01F4);
        assert_eq!(LvxRegister::from_raw(register.raw()), Ok(register));
    }

    #[test]
    fn computes_percent_at_u16_limits_without_overflow() {
        let max_period = LvxRegister::from_percent(u16::MAX, 99).unwrap();

        assert_eq!(max_period.period(), u16::MAX);
        assert_eq!(max_period.duty(), 64879);
        assert_eq!(max_period.percent(), 98);
    }
}
