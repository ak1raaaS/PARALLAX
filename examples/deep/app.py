from dep import scale


def app(flag, items):
    value = 0
    try:
        for item in items:
            if flag:
                value = scale(item)
            else:
                continue
    except ValueError:
        raise
    return value
