# Independent synthetic experiments. Do not source the planning code.
set.seed(1845)
for (paired in c(FALSE,TRUE)) {
  n <- if (paired) 10 else 17
  for (effect in c(0,1)) {
    success <- replicate(100000,{
      x <- rnorm(n, effect)
      y <- if (paired) rnorm(n) else NULL
      if (paired) t.test(y+x,y,paired=TRUE)$p.value <= .05 else
        t.test(x,rnorm(n),var.equal=FALSE)$p.value <= .05
    })
    print(c(paired=paired,effect=effect,rejections=sum(success),power=mean(success),
            se=sd(success)/sqrt(length(success))))
  }
}
