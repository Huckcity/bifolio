// Generated from Unicode CLDR 49 supplemental plurals.json & ordinals.json (Unicode-3.0).
// Do not hand-edit rule tables; regenerate from cldr-core when upgrading CLDR.

use bifolio_core::PluralCategory;

use super::{Operand, Relation, Rule};

const RULE_SET_0: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[&[Relation {
        operand: Operand::N,
        modulo: None,
        negated: false,
        ranges: &[(1, 1)],
    }]],
}];
const RULE_SET_1: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[&[Relation {
        operand: Operand::N,
        modulo: None,
        negated: false,
        ranges: &[(0, 1)],
    }]],
}];
const RULE_SET_2: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[
        &[Relation {
            operand: Operand::I,
            modulo: None,
            negated: false,
            ranges: &[(0, 0)],
        }],
        &[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }],
    ],
}];
const RULE_SET_3: &[Rule] = &[
    Rule {
        category: PluralCategory::Zero,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(0, 0)],
        }]],
    },
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: Some(100),
            negated: false,
            ranges: &[(3, 10)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: Some(100),
            negated: false,
            ranges: &[(11, 99)],
        }]],
    },
];
const RULE_SET_4: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[&[
        Relation {
            operand: Operand::I,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        },
        Relation {
            operand: Operand::V,
            modulo: None,
            negated: false,
            ranges: &[(0, 0)],
        },
    ]],
}];
const RULE_SET_5: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(2, 4)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(12, 14)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[
            &[Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(0, 0)],
            }],
            &[Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(5, 9)],
            }],
            &[Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: false,
                ranges: &[(11, 14)],
            }],
        ],
    },
];
const RULE_SET_6: &[Rule] = &[
    Rule {
        category: PluralCategory::Zero,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(0, 0)],
        }]],
    },
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
];
const RULE_SET_7: &[Rule] = &[];
const RULE_SET_8: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11), (71, 71), (91, 91)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(2, 2)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(12, 12), (72, 72), (92, 92)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(3, 4), (9, 9)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(10, 19), (70, 79), (90, 99)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: None,
                negated: true,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(1000000),
                negated: false,
                ranges: &[(0, 0)],
            },
        ]],
    },
];
const RULE_SET_9: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(1, 1)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(100),
                    negated: true,
                    ranges: &[(11, 11)],
                },
            ],
            &[
                Relation {
                    operand: Operand::F,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(1, 1)],
                },
                Relation {
                    operand: Operand::F,
                    modulo: Some(100),
                    negated: true,
                    ranges: &[(11, 11)],
                },
            ],
        ],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(2, 4)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(100),
                    negated: true,
                    ranges: &[(12, 14)],
                },
            ],
            &[
                Relation {
                    operand: Operand::F,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(2, 4)],
                },
                Relation {
                    operand: Operand::F,
                    modulo: Some(100),
                    negated: true,
                    ranges: &[(12, 14)],
                },
            ],
        ],
    },
];
const RULE_SET_10: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[
            &[
                Relation {
                    operand: Operand::E,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: None,
                    negated: true,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(1000000),
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
            ],
            &[Relation {
                operand: Operand::E,
                modulo: None,
                negated: true,
                ranges: &[(0, 5)],
            }],
        ],
    },
];
const RULE_SET_11: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[
        &[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(1, 1), (2, 2), (3, 3)],
            },
        ],
        &[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: true,
                ranges: &[(4, 4), (6, 6), (9, 9)],
            },
        ],
        &[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: true,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::F,
                modulo: Some(10),
                negated: true,
                ranges: &[(4, 4), (6, 6), (9, 9)],
            },
        ],
    ],
}];
const RULE_SET_12: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(2, 4)],
            },
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::V,
            modulo: None,
            negated: true,
            ranges: &[(0, 0)],
        }]],
    },
];
const RULE_SET_13: &[Rule] = &[
    Rule {
        category: PluralCategory::Zero,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(0, 0)],
        }]],
    },
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(3, 3)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(6, 6)],
        }]],
    },
];
const RULE_SET_14: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[
        &[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }],
        &[
            Relation {
                operand: Operand::T,
                modulo: None,
                negated: true,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(0, 0), (1, 1)],
            },
        ],
    ],
}];
const RULE_SET_15: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(100),
                    negated: false,
                    ranges: &[(1, 1)],
                },
            ],
            &[Relation {
                operand: Operand::F,
                modulo: Some(100),
                negated: false,
                ranges: &[(1, 1)],
            }],
        ],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(100),
                    negated: false,
                    ranges: &[(2, 2)],
                },
            ],
            &[Relation {
                operand: Operand::F,
                modulo: Some(100),
                negated: false,
                ranges: &[(2, 2)],
            }],
        ],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(100),
                    negated: false,
                    ranges: &[(3, 4)],
                },
            ],
            &[Relation {
                operand: Operand::F,
                modulo: Some(100),
                negated: false,
                ranges: &[(3, 4)],
            }],
        ],
    },
];
const RULE_SET_16: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[
            &[
                Relation {
                    operand: Operand::E,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: None,
                    negated: true,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(1000000),
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
            ],
            &[Relation {
                operand: Operand::E,
                modulo: None,
                negated: true,
                ranges: &[(0, 5)],
            }],
        ],
    },
];
const RULE_SET_17: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[&[Relation {
        operand: Operand::I,
        modulo: None,
        negated: false,
        ranges: &[(0, 0), (1, 1)],
    }]],
}];
const RULE_SET_18: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::I,
            modulo: None,
            negated: false,
            ranges: &[(0, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[
            &[
                Relation {
                    operand: Operand::E,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: None,
                    negated: true,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(1000000),
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
            ],
            &[Relation {
                operand: Operand::E,
                modulo: None,
                negated: true,
                ranges: &[(0, 5)],
            }],
        ],
    },
];
const RULE_SET_19: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(3, 6)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(7, 10)],
        }]],
    },
];
const RULE_SET_20: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1), (11, 11)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2), (12, 12)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(3, 10), (13, 19)],
        }]],
    },
];
const RULE_SET_21: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(2, 2)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: false,
                ranges: &[(0, 0), (20, 20), (40, 40), (60, 60), (80, 80)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::V,
            modulo: None,
            negated: true,
            ranges: &[(0, 0)],
        }]],
    },
];
const RULE_SET_22: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[
            &[
                Relation {
                    operand: Operand::I,
                    modulo: None,
                    negated: false,
                    ranges: &[(1, 1)],
                },
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
            ],
            &[
                Relation {
                    operand: Operand::I,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: true,
                    ranges: &[(0, 0)],
                },
            ],
        ],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(2, 2)],
            },
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
        ]],
    },
];
const RULE_SET_23: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[
        &[
            Relation {
                operand: Operand::T,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11)],
            },
        ],
        &[
            Relation {
                operand: Operand::T,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::T,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11)],
            },
        ],
    ],
}];
const RULE_SET_24: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2)],
        }]],
    },
];
const RULE_SET_25: &[Rule] = &[
    Rule {
        category: PluralCategory::Zero,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(0, 0)],
        }]],
    },
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[
            &[Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: false,
                ranges: &[(2, 2), (22, 22), (42, 42), (62, 62), (82, 82)],
            }],
            &[
                Relation {
                    operand: Operand::N,
                    modulo: Some(1000),
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::N,
                    modulo: Some(100000),
                    negated: false,
                    ranges: &[
                        (1000, 20000),
                        (40000, 40000),
                        (60000, 60000),
                        (80000, 80000),
                    ],
                },
            ],
            &[
                Relation {
                    operand: Operand::N,
                    modulo: None,
                    negated: true,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::N,
                    modulo: Some(1000000),
                    negated: false,
                    ranges: &[(100000, 100000)],
                },
            ],
        ],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: Some(100),
            negated: false,
            ranges: &[(3, 3), (23, 23), (43, 43), (63, 63), (83, 83)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: None,
                negated: true,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: false,
                ranges: &[(1, 1), (21, 21), (41, 41), (61, 61), (81, 81)],
            },
        ]],
    },
];
const RULE_SET_26: &[Rule] = &[
    Rule {
        category: PluralCategory::Zero,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(0, 0)],
        }]],
    },
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(0, 0), (1, 1)],
            },
            Relation {
                operand: Operand::N,
                modulo: None,
                negated: true,
                ranges: &[(0, 0)],
            },
        ]],
    },
];
const RULE_SET_27: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 19)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(2, 9)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 19)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::F,
            modulo: None,
            negated: true,
            ranges: &[(0, 0)],
        }]],
    },
];
const RULE_SET_28: &[Rule] = &[
    Rule {
        category: PluralCategory::Zero,
        any_of: &[
            &[Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(0, 0)],
            }],
            &[Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: false,
                ranges: &[(11, 19)],
            }],
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(2, 2)],
                },
                Relation {
                    operand: Operand::F,
                    modulo: Some(100),
                    negated: false,
                    ranges: &[(11, 19)],
                },
            ],
        ],
    },
    Rule {
        category: PluralCategory::One,
        any_of: &[
            &[
                Relation {
                    operand: Operand::N,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(1, 1)],
                },
                Relation {
                    operand: Operand::N,
                    modulo: Some(100),
                    negated: true,
                    ranges: &[(11, 11)],
                },
            ],
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(2, 2)],
                },
                Relation {
                    operand: Operand::F,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(1, 1)],
                },
                Relation {
                    operand: Operand::F,
                    modulo: Some(100),
                    negated: true,
                    ranges: &[(11, 11)],
                },
            ],
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: true,
                    ranges: &[(2, 2)],
                },
                Relation {
                    operand: Operand::F,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(1, 1)],
                },
            ],
        ],
    },
];
const RULE_SET_29: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[
        &[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11)],
            },
        ],
        &[
            Relation {
                operand: Operand::F,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::F,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11)],
            },
        ],
    ],
}];
const RULE_SET_30: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[
            &[Relation {
                operand: Operand::V,
                modulo: None,
                negated: true,
                ranges: &[(0, 0)],
            }],
            &[Relation {
                operand: Operand::N,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            }],
            &[
                Relation {
                    operand: Operand::N,
                    modulo: None,
                    negated: true,
                    ranges: &[(1, 1)],
                },
                Relation {
                    operand: Operand::N,
                    modulo: Some(100),
                    negated: false,
                    ranges: &[(1, 19)],
                },
            ],
        ],
    },
];
const RULE_SET_31: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[
            &[Relation {
                operand: Operand::N,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            }],
            &[Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: false,
                ranges: &[(3, 10)],
            }],
        ],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: Some(100),
            negated: false,
            ranges: &[(11, 19)],
        }]],
    },
];
const RULE_SET_32: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(2, 4)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(12, 14)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: None,
                    negated: true,
                    ranges: &[(1, 1)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(0, 1)],
                },
            ],
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(5, 9)],
                },
            ],
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(100),
                    negated: false,
                    ranges: &[(12, 14)],
                },
            ],
        ],
    },
];
const RULE_SET_33: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(2, 4)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(12, 14)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(0, 0)],
                },
            ],
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(10),
                    negated: false,
                    ranges: &[(5, 9)],
                },
            ],
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(100),
                    negated: false,
                    ranges: &[(11, 14)],
                },
            ],
        ],
    },
];
const RULE_SET_34: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: None,
                negated: true,
                ranges: &[(2, 2)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(2, 9)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 19)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::F,
            modulo: None,
            negated: true,
            ranges: &[(0, 0)],
        }]],
    },
];
const RULE_SET_35: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[
            &[Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            }],
            &[Relation {
                operand: Operand::N,
                modulo: None,
                negated: false,
                ranges: &[(1, 1)],
            }],
        ],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 10)],
        }]],
    },
];
const RULE_SET_36: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[
        &[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(0, 0), (1, 1)],
        }],
        &[
            Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::F,
                modulo: None,
                negated: false,
                ranges: &[(1, 1)],
            },
        ],
    ],
}];
const RULE_SET_37: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: false,
                ranges: &[(1, 1)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[
            Relation {
                operand: Operand::V,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: false,
                ranges: &[(2, 2)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[
            &[
                Relation {
                    operand: Operand::V,
                    modulo: None,
                    negated: false,
                    ranges: &[(0, 0)],
                },
                Relation {
                    operand: Operand::I,
                    modulo: Some(100),
                    negated: false,
                    ranges: &[(3, 4)],
                },
            ],
            &[Relation {
                operand: Operand::V,
                modulo: None,
                negated: true,
                ranges: &[(0, 0)],
            }],
        ],
    },
];
const RULE_SET_38: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[
        &[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(0, 1)],
        }],
        &[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(11, 99)],
        }],
    ],
}];
const RULE_SET_39: &[Rule] = &[Rule {
    category: PluralCategory::Few,
    any_of: &[&[Relation {
        operand: Operand::I,
        modulo: Some(100),
        negated: false,
        ranges: &[(2, 19)],
    }]],
}];
const RULE_SET_40: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1), (5, 5), (7, 7), (8, 8), (9, 9), (10, 10)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2), (3, 3)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(4, 4)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(6, 6)],
        }]],
    },
];
const RULE_SET_41: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[
            &[Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1), (2, 2), (5, 5), (7, 7), (8, 8)],
            }],
            &[Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: false,
                ranges: &[(20, 20), (50, 50), (70, 70), (80, 80)],
            }],
        ],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[
            &[Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(3, 3), (4, 4)],
            }],
            &[Relation {
                operand: Operand::I,
                modulo: Some(1000),
                negated: false,
                ranges: &[
                    (100, 100),
                    (200, 200),
                    (300, 300),
                    (400, 400),
                    (500, 500),
                    (600, 600),
                    (700, 700),
                    (800, 800),
                    (900, 900),
                ],
            }],
        ],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[
            &[Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            }],
            &[Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(6, 6)],
            }],
            &[Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: false,
                ranges: &[(40, 40), (60, 60), (90, 90)],
            }],
        ],
    },
];
const RULE_SET_42: &[Rule] = &[Rule {
    category: PluralCategory::Few,
    any_of: &[&[
        Relation {
            operand: Operand::N,
            modulo: Some(10),
            negated: false,
            ranges: &[(2, 2), (3, 3)],
        },
        Relation {
            operand: Operand::N,
            modulo: Some(100),
            negated: true,
            ranges: &[(12, 12), (13, 13)],
        },
    ]],
}];
const RULE_SET_43: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(2, 2)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(12, 12)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(3, 3), (4, 4)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(13, 13), (14, 14)],
            },
        ]],
    },
];
const RULE_SET_44: &[Rule] = &[
    Rule {
        category: PluralCategory::Zero,
        any_of: &[&[Relation {
            operand: Operand::I,
            modulo: None,
            negated: false,
            ranges: &[(0, 0)],
        }]],
    },
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::I,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::I,
            modulo: None,
            negated: false,
            ranges: &[(2, 2), (3, 3), (4, 4), (5, 5), (6, 6)],
        }]],
    },
];
const RULE_SET_45: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1), (3, 3)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(4, 4)],
        }]],
    },
];
const RULE_SET_46: &[Rule] = &[
    Rule {
        category: PluralCategory::Zero,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(0, 0), (7, 7), (8, 8), (9, 9)],
        }]],
    },
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(3, 3), (4, 4)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(5, 5), (6, 6)],
        }]],
    },
];
const RULE_SET_47: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(2, 2)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(12, 12)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(3, 3)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(13, 13)],
            },
        ]],
    },
];
const RULE_SET_48: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[&[
        Relation {
            operand: Operand::N,
            modulo: Some(10),
            negated: false,
            ranges: &[(1, 1), (3, 3)],
        },
        Relation {
            operand: Operand::N,
            modulo: Some(100),
            negated: true,
            ranges: &[(11, 11)],
        },
    ]],
}];
const RULE_SET_49: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1), (11, 11)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2), (12, 12)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(3, 3), (13, 13)],
        }]],
    },
];
const RULE_SET_50: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2), (3, 3)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(4, 4)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(6, 6)],
        }]],
    },
];
const RULE_SET_51: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[&[Relation {
        operand: Operand::N,
        modulo: None,
        negated: false,
        ranges: &[(1, 1), (5, 5)],
    }]],
}];
const RULE_SET_52: &[Rule] = &[Rule {
    category: PluralCategory::Many,
    any_of: &[&[Relation {
        operand: Operand::N,
        modulo: None,
        negated: false,
        ranges: &[(11, 11), (8, 8), (80, 80), (800, 800)],
    }]],
}];
const RULE_SET_53: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::I,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[
            &[Relation {
                operand: Operand::I,
                modulo: None,
                negated: false,
                ranges: &[(0, 0)],
            }],
            &[Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: false,
                ranges: &[(2, 20), (40, 40), (60, 60), (80, 80)],
            }],
        ],
    },
];
const RULE_SET_54: &[Rule] = &[Rule {
    category: PluralCategory::Many,
    any_of: &[
        &[Relation {
            operand: Operand::N,
            modulo: Some(10),
            negated: false,
            ranges: &[(6, 6)],
        }],
        &[Relation {
            operand: Operand::N,
            modulo: Some(10),
            negated: false,
            ranges: &[(9, 9)],
        }],
        &[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(0, 0)],
            },
            Relation {
                operand: Operand::N,
                modulo: None,
                negated: true,
                ranges: &[(0, 0)],
            },
        ],
    ],
}];
const RULE_SET_55: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2), (3, 3)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(4, 4)],
        }]],
    },
];
const RULE_SET_56: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[
            &[Relation {
                operand: Operand::N,
                modulo: None,
                negated: false,
                ranges: &[(1, 4)],
            }],
            &[Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: false,
                ranges: &[(1, 4), (21, 24), (41, 44), (61, 64), (81, 84)],
            }],
        ],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[
            &[Relation {
                operand: Operand::N,
                modulo: None,
                negated: false,
                ranges: &[(5, 5)],
            }],
            &[Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: false,
                ranges: &[(5, 5)],
            }],
        ],
    },
];
const RULE_SET_57: &[Rule] = &[Rule {
    category: PluralCategory::Many,
    any_of: &[&[Relation {
        operand: Operand::N,
        modulo: None,
        negated: false,
        ranges: &[(11, 11), (8, 8), (80, 89), (800, 899)],
    }]],
}];
const RULE_SET_58: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(1, 1)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(11, 11)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(2, 2)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(12, 12)],
            },
        ]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[
            Relation {
                operand: Operand::I,
                modulo: Some(10),
                negated: false,
                ranges: &[(7, 7), (8, 8)],
            },
            Relation {
                operand: Operand::I,
                modulo: Some(100),
                negated: true,
                ranges: &[(17, 17), (18, 18)],
            },
        ]],
    },
];
const RULE_SET_59: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[&[Relation {
        operand: Operand::N,
        modulo: None,
        negated: false,
        ranges: &[(1, 4)],
    }]],
}];
const RULE_SET_60: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1), (5, 5), (7, 9)],
        }]],
    },
    Rule {
        category: PluralCategory::Two,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(2, 2), (3, 3)],
        }]],
    },
    Rule {
        category: PluralCategory::Few,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(4, 4)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(6, 6)],
        }]],
    },
];
const RULE_SET_61: &[Rule] = &[
    Rule {
        category: PluralCategory::One,
        any_of: &[&[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(1, 1)],
        }]],
    },
    Rule {
        category: PluralCategory::Many,
        any_of: &[&[
            Relation {
                operand: Operand::N,
                modulo: Some(10),
                negated: false,
                ranges: &[(4, 4)],
            },
            Relation {
                operand: Operand::N,
                modulo: Some(100),
                negated: true,
                ranges: &[(14, 14)],
            },
        ]],
    },
];
const RULE_SET_62: &[Rule] = &[Rule {
    category: PluralCategory::One,
    any_of: &[&[
        Relation {
            operand: Operand::N,
            modulo: Some(10),
            negated: false,
            ranges: &[(1, 1), (2, 2)],
        },
        Relation {
            operand: Operand::N,
            modulo: Some(100),
            negated: true,
            ranges: &[(11, 11), (12, 12)],
        },
    ]],
}];
const RULE_SET_63: &[Rule] = &[Rule {
    category: PluralCategory::Few,
    any_of: &[
        &[Relation {
            operand: Operand::N,
            modulo: Some(10),
            negated: false,
            ranges: &[(6, 6), (9, 9)],
        }],
        &[Relation {
            operand: Operand::N,
            modulo: None,
            negated: false,
            ranges: &[(10, 10)],
        }],
    ],
}];
const RULE_SET_64: &[Rule] = &[Rule {
    category: PluralCategory::Few,
    any_of: &[&[
        Relation {
            operand: Operand::N,
            modulo: Some(10),
            negated: false,
            ranges: &[(3, 3)],
        },
        Relation {
            operand: Operand::N,
            modulo: Some(100),
            negated: true,
            ranges: &[(13, 13)],
        },
    ]],
}];

/// Sorted table of all 225 CLDR 49 cardinal plural rule sets.
pub(crate) const CARDINAL_RULES: &[(&str, &[Rule])] = &[
    ("af", RULE_SET_0),
    ("ak", RULE_SET_1),
    ("am", RULE_SET_2),
    ("an", RULE_SET_0),
    ("ar", RULE_SET_3),
    ("ars", RULE_SET_3),
    ("as", RULE_SET_2),
    ("asa", RULE_SET_0),
    ("ast", RULE_SET_4),
    ("az", RULE_SET_0),
    ("bal", RULE_SET_0),
    ("be", RULE_SET_5),
    ("bem", RULE_SET_0),
    ("bez", RULE_SET_0),
    ("bg", RULE_SET_0),
    ("bho", RULE_SET_1),
    ("blo", RULE_SET_6),
    ("bm", RULE_SET_7),
    ("bn", RULE_SET_2),
    ("bo", RULE_SET_7),
    ("br", RULE_SET_8),
    ("brx", RULE_SET_0),
    ("bs", RULE_SET_9),
    ("ca", RULE_SET_10),
    ("ce", RULE_SET_0),
    ("ceb", RULE_SET_11),
    ("cgg", RULE_SET_0),
    ("chr", RULE_SET_0),
    ("ckb", RULE_SET_0),
    ("cs", RULE_SET_12),
    ("csw", RULE_SET_1),
    ("cv", RULE_SET_6),
    ("cy", RULE_SET_13),
    ("da", RULE_SET_14),
    ("de", RULE_SET_4),
    ("doi", RULE_SET_2),
    ("dsb", RULE_SET_15),
    ("dv", RULE_SET_0),
    ("dz", RULE_SET_7),
    ("ee", RULE_SET_0),
    ("el", RULE_SET_0),
    ("en", RULE_SET_4),
    ("eo", RULE_SET_0),
    ("es", RULE_SET_16),
    ("et", RULE_SET_4),
    ("eu", RULE_SET_0),
    ("fa", RULE_SET_2),
    ("ff", RULE_SET_17),
    ("fi", RULE_SET_4),
    ("fil", RULE_SET_11),
    ("fo", RULE_SET_0),
    ("fr", RULE_SET_18),
    ("fur", RULE_SET_0),
    ("fy", RULE_SET_4),
    ("ga", RULE_SET_19),
    ("gd", RULE_SET_20),
    ("gl", RULE_SET_10),
    ("gsw", RULE_SET_0),
    ("gu", RULE_SET_2),
    ("guw", RULE_SET_1),
    ("gv", RULE_SET_21),
    ("ha", RULE_SET_0),
    ("haw", RULE_SET_0),
    ("he", RULE_SET_22),
    ("hi", RULE_SET_2),
    ("hnj", RULE_SET_7),
    ("hr", RULE_SET_9),
    ("hsb", RULE_SET_15),
    ("hu", RULE_SET_0),
    ("hy", RULE_SET_17),
    ("ia", RULE_SET_4),
    ("id", RULE_SET_7),
    ("ie", RULE_SET_4),
    ("ig", RULE_SET_7),
    ("ii", RULE_SET_7),
    ("io", RULE_SET_4),
    ("is", RULE_SET_23),
    ("it", RULE_SET_10),
    ("iu", RULE_SET_24),
    ("ja", RULE_SET_7),
    ("jbo", RULE_SET_7),
    ("jgo", RULE_SET_0),
    ("jmc", RULE_SET_0),
    ("jv", RULE_SET_7),
    ("jw", RULE_SET_7),
    ("ka", RULE_SET_0),
    ("kab", RULE_SET_17),
    ("kaj", RULE_SET_0),
    ("kcg", RULE_SET_0),
    ("kde", RULE_SET_7),
    ("kea", RULE_SET_7),
    ("kk", RULE_SET_0),
    ("kkj", RULE_SET_0),
    ("kl", RULE_SET_0),
    ("km", RULE_SET_7),
    ("kn", RULE_SET_2),
    ("ko", RULE_SET_7),
    ("kok", RULE_SET_2),
    ("kok-Latn", RULE_SET_2),
    ("ks", RULE_SET_0),
    ("ksb", RULE_SET_0),
    ("ksh", RULE_SET_6),
    ("ku", RULE_SET_0),
    ("kw", RULE_SET_25),
    ("ky", RULE_SET_0),
    ("lag", RULE_SET_26),
    ("lb", RULE_SET_0),
    ("lg", RULE_SET_0),
    ("lij", RULE_SET_4),
    ("lkt", RULE_SET_7),
    ("lld", RULE_SET_10),
    ("ln", RULE_SET_1),
    ("lo", RULE_SET_7),
    ("lt", RULE_SET_27),
    ("lv", RULE_SET_28),
    ("mas", RULE_SET_0),
    ("mg", RULE_SET_1),
    ("mgo", RULE_SET_0),
    ("mk", RULE_SET_29),
    ("ml", RULE_SET_0),
    ("mn", RULE_SET_0),
    ("mo", RULE_SET_30),
    ("mr", RULE_SET_0),
    ("ms", RULE_SET_7),
    ("mt", RULE_SET_31),
    ("my", RULE_SET_7),
    ("nah", RULE_SET_0),
    ("naq", RULE_SET_24),
    ("nb", RULE_SET_0),
    ("nd", RULE_SET_0),
    ("ne", RULE_SET_0),
    ("nl", RULE_SET_4),
    ("nn", RULE_SET_0),
    ("nnh", RULE_SET_0),
    ("no", RULE_SET_0),
    ("nqo", RULE_SET_7),
    ("nr", RULE_SET_0),
    ("nso", RULE_SET_1),
    ("ny", RULE_SET_0),
    ("nyn", RULE_SET_0),
    ("om", RULE_SET_0),
    ("or", RULE_SET_0),
    ("os", RULE_SET_0),
    ("osa", RULE_SET_7),
    ("pa", RULE_SET_1),
    ("pap", RULE_SET_0),
    ("pcm", RULE_SET_2),
    ("pl", RULE_SET_32),
    ("prg", RULE_SET_28),
    ("ps", RULE_SET_0),
    ("pt", RULE_SET_18),
    ("pt-PT", RULE_SET_10),
    ("rm", RULE_SET_0),
    ("ro", RULE_SET_30),
    ("rof", RULE_SET_0),
    ("ru", RULE_SET_33),
    ("rwk", RULE_SET_0),
    ("sah", RULE_SET_7),
    ("saq", RULE_SET_0),
    ("sat", RULE_SET_24),
    ("sc", RULE_SET_4),
    ("scn", RULE_SET_10),
    ("sd", RULE_SET_0),
    ("sdh", RULE_SET_0),
    ("se", RULE_SET_24),
    ("seh", RULE_SET_0),
    ("ses", RULE_SET_7),
    ("sg", RULE_SET_7),
    ("sgs", RULE_SET_34),
    ("sh", RULE_SET_9),
    ("shi", RULE_SET_35),
    ("si", RULE_SET_36),
    ("sk", RULE_SET_12),
    ("sl", RULE_SET_37),
    ("sma", RULE_SET_24),
    ("smi", RULE_SET_24),
    ("smj", RULE_SET_24),
    ("smn", RULE_SET_24),
    ("sms", RULE_SET_24),
    ("sn", RULE_SET_0),
    ("so", RULE_SET_0),
    ("sq", RULE_SET_0),
    ("sr", RULE_SET_9),
    ("ss", RULE_SET_0),
    ("ssy", RULE_SET_0),
    ("st", RULE_SET_0),
    ("su", RULE_SET_7),
    ("sv", RULE_SET_4),
    ("sw", RULE_SET_4),
    ("syr", RULE_SET_0),
    ("ta", RULE_SET_0),
    ("te", RULE_SET_0),
    ("teo", RULE_SET_0),
    ("tg", RULE_SET_2),
    ("th", RULE_SET_7),
    ("ti", RULE_SET_1),
    ("tig", RULE_SET_0),
    ("tk", RULE_SET_0),
    ("tl", RULE_SET_11),
    ("tn", RULE_SET_0),
    ("to", RULE_SET_7),
    ("tpi", RULE_SET_7),
    ("tr", RULE_SET_0),
    ("ts", RULE_SET_0),
    ("tzm", RULE_SET_38),
    ("ug", RULE_SET_0),
    ("uk", RULE_SET_33),
    ("und", RULE_SET_7),
    ("ur", RULE_SET_4),
    ("uz", RULE_SET_0),
    ("ve", RULE_SET_0),
    ("vec", RULE_SET_10),
    ("vi", RULE_SET_2),
    ("vo", RULE_SET_0),
    ("vun", RULE_SET_0),
    ("wa", RULE_SET_1),
    ("wae", RULE_SET_0),
    ("wo", RULE_SET_7),
    ("xh", RULE_SET_0),
    ("xog", RULE_SET_0),
    ("yi", RULE_SET_4),
    ("yo", RULE_SET_7),
    ("yue", RULE_SET_7),
    ("zh", RULE_SET_7),
    ("zu", RULE_SET_2),
];

/// Sorted table of all 109 CLDR 49 ordinal plural rule sets.
pub(crate) const ORDINAL_RULES: &[(&str, &[Rule])] = &[
    ("af", RULE_SET_39),
    ("am", RULE_SET_7),
    ("an", RULE_SET_7),
    ("ar", RULE_SET_7),
    ("as", RULE_SET_40),
    ("ast", RULE_SET_7),
    ("az", RULE_SET_41),
    ("bal", RULE_SET_0),
    ("be", RULE_SET_42),
    ("bg", RULE_SET_43),
    ("blo", RULE_SET_44),
    ("bn", RULE_SET_40),
    ("bs", RULE_SET_7),
    ("ca", RULE_SET_45),
    ("ce", RULE_SET_7),
    ("cs", RULE_SET_7),
    ("cv", RULE_SET_7),
    ("cy", RULE_SET_46),
    ("da", RULE_SET_7),
    ("de", RULE_SET_7),
    ("dsb", RULE_SET_7),
    ("el", RULE_SET_7),
    ("en", RULE_SET_47),
    ("es", RULE_SET_48),
    ("et", RULE_SET_7),
    ("eu", RULE_SET_7),
    ("fa", RULE_SET_7),
    ("fi", RULE_SET_7),
    ("fil", RULE_SET_0),
    ("fr", RULE_SET_0),
    ("fy", RULE_SET_7),
    ("ga", RULE_SET_0),
    ("gd", RULE_SET_49),
    ("gl", RULE_SET_7),
    ("gsw", RULE_SET_7),
    ("gu", RULE_SET_50),
    ("he", RULE_SET_7),
    ("hi", RULE_SET_50),
    ("hr", RULE_SET_7),
    ("hsb", RULE_SET_7),
    ("hu", RULE_SET_51),
    ("hy", RULE_SET_0),
    ("ia", RULE_SET_7),
    ("id", RULE_SET_7),
    ("ie", RULE_SET_7),
    ("is", RULE_SET_7),
    ("it", RULE_SET_52),
    ("ja", RULE_SET_7),
    ("ka", RULE_SET_53),
    ("kk", RULE_SET_54),
    ("km", RULE_SET_7),
    ("kn", RULE_SET_7),
    ("ko", RULE_SET_7),
    ("kok", RULE_SET_55),
    ("kok-Latn", RULE_SET_55),
    ("kw", RULE_SET_56),
    ("ky", RULE_SET_7),
    ("lij", RULE_SET_57),
    ("lld", RULE_SET_52),
    ("lo", RULE_SET_0),
    ("lt", RULE_SET_7),
    ("lv", RULE_SET_7),
    ("mk", RULE_SET_58),
    ("ml", RULE_SET_7),
    ("mn", RULE_SET_7),
    ("mo", RULE_SET_0),
    ("mr", RULE_SET_55),
    ("ms", RULE_SET_0),
    ("my", RULE_SET_7),
    ("nb", RULE_SET_7),
    ("ne", RULE_SET_59),
    ("nl", RULE_SET_7),
    ("no", RULE_SET_7),
    ("or", RULE_SET_60),
    ("pa", RULE_SET_7),
    ("pl", RULE_SET_7),
    ("prg", RULE_SET_7),
    ("ps", RULE_SET_7),
    ("pt", RULE_SET_7),
    ("ro", RULE_SET_0),
    ("ru", RULE_SET_7),
    ("sc", RULE_SET_52),
    ("scn", RULE_SET_57),
    ("sd", RULE_SET_7),
    ("sh", RULE_SET_7),
    ("si", RULE_SET_7),
    ("sk", RULE_SET_7),
    ("sl", RULE_SET_7),
    ("sq", RULE_SET_61),
    ("sr", RULE_SET_7),
    ("sv", RULE_SET_62),
    ("sw", RULE_SET_7),
    ("ta", RULE_SET_7),
    ("te", RULE_SET_7),
    ("tg", RULE_SET_7),
    ("th", RULE_SET_7),
    ("tk", RULE_SET_63),
    ("tl", RULE_SET_0),
    ("tpi", RULE_SET_7),
    ("tr", RULE_SET_7),
    ("uk", RULE_SET_64),
    ("und", RULE_SET_7),
    ("ur", RULE_SET_7),
    ("uz", RULE_SET_7),
    ("vec", RULE_SET_52),
    ("vi", RULE_SET_0),
    ("yue", RULE_SET_7),
    ("zh", RULE_SET_7),
    ("zu", RULE_SET_7),
];
